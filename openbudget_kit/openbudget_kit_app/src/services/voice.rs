//! Speaking to the app: the device records a note, OpenBudget's reader
//! writes it down with a transcription model, and
//! [`openbudget_intake::spoken::written`] writes it the way it would be
//! typed, so it goes through the same reader and the same checks. Nothing
//! changes money until the note's action is pressed.
//!
//! The browser's `MediaRecorder` records on the web. Native hosts have no
//! recorder wired up yet, so [`can_listen`] says no there and nothing offers
//! to listen. One recording runs at a time, for at most a minute
//! (`MAX_AUDIO_SECONDS`), and nothing is sent before the person's yes on
//! this device ([`agreed`]).
#![cfg_attr(
	not(any(test, all(target_arch = "wasm32", feature = "web"))),
	allow(dead_code, reason = "only the web records so far")
)]

use std::rc::Rc;

use crate::services::reader;
use crate::services::reader::AudioType;
use crate::services::reader::Consent;
use crate::services::reader::Refusal;
use crate::services::session::Session;
use crate::services::tasks;

/// What happens to a spoken note, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
	/// The recording stopped and is being written down.
	Writing,
	/// What was said, as the provider wrote it.
	Words(String),
	/// The note is finished, with or without words.
	Ended,
	/// The note could not be recorded or written down.
	Trouble(Trouble),
}

/// Why a note could not be recorded or written down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trouble {
	/// The person or the browser said no to the microphone.
	Denied,
	/// Nothing could be heard in it.
	NoSpeech,
	/// The recorder, the network or the provider failed.
	Failed,
	/// Writing notes down is not switched on where this app runs.
	NotOn,
	/// The person's plan does not include it.
	NoPlan,
	/// The person uses their own AI key.
	OwnKey,
	/// This month's AI uses are used up.
	UsedUp,
	/// The recording is longer than the reader takes.
	TooLong,
	/// Too many notes at once.
	Busy,
	/// The person has to sign in again.
	SignedOut,
}

impl Trouble {
	/// What to do about it.
	pub(crate) fn message(self) -> String {
		use openbudget_messages::En;
		use openbudget_messages::Messages;
		match self {
			Self::Denied => En.speech_denied().into(),
			Self::NoSpeech => En.speech_nothing().into(),
			Self::Failed => En.speech_failed().into(),
			Self::NotOn => En.speech_not_on().into(),
			Self::NoPlan => En.speech_no_plan().into(),
			Self::OwnKey => En.speech_own_key().into(),
			Self::UsedUp => En.speech_used_up().into(),
			Self::TooLong => En.speech_too_long().into(),
			Self::Busy => En.speech_busy().into(),
			Self::SignedOut => En.speech_signed_out().into(),
		}
	}
}

impl From<Refusal> for Trouble {
	fn from(refusal: Refusal) -> Self {
		match refusal {
			Refusal::NotOn => Self::NotOn,
			Refusal::NoPlan => Self::NoPlan,
			Refusal::OwnKey => Self::OwnKey,
			Refusal::UsedUp => Self::UsedUp,
			Refusal::TooLarge => Self::TooLong,
			Refusal::CantRead => Self::NoSpeech,
			Refusal::Busy => Self::Busy,
			Refusal::SignedOut => Self::SignedOut,
			Refusal::Expired | Refusal::Failed => Self::Failed,
		}
	}
}

/// What the recorder hands back when it stops.
#[derive(Debug)]
pub(crate) enum Recorded {
	Audio { kind: AudioType, audio: Vec<u8> },
	/// It stopped before anything was recorded.
	Nothing,
	Trouble(Trouble),
}

/// Whether this device can record a note.
pub(crate) fn can_listen() -> bool {
	#[cfg(test)]
	{
		test::CAN_LISTEN.with(std::cell::Cell::get)
	}
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	{
		browser::supported()
	}
	#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web"))))]
	{
		false
	}
}

/// Whether the person said yes to sending recordings on this device.
pub(crate) async fn agreed() -> bool {
	reader::agreed(Consent::Speech).await
}

/// Remembers the person's yes to sending recordings on this device.
pub(crate) async fn agree() {
	reader::agree(Consent::Speech).await;
}

/// Records a note in `entity_id` until [`stop`] or the time limit, then has
/// it written down, telling `heard` each step until [`Heard::Ended`]. A
/// recording already running stops first. Says whether recording started.
pub(crate) fn listen(session: &Session, entity_id: &str, heard: impl Fn(Heard) + 'static) -> bool {
	let heard: Rc<dyn Fn(Heard)> = Rc::new(heard);
	let session = session.clone();
	let entity_id = entity_id.to_owned();
	record(move |recorded| {
		match recorded {
			Recorded::Audio { kind, audio } => {
				heard(Heard::Writing);
				let heard = heard.clone();
				let session = session.clone();
				let entity_id = entity_id.clone();
				tasks::spawn(async move {
					match reader::transcribe(&session, &entity_id, kind, audio).await {
						Ok(words) => heard(Heard::Words(words)),
						Err(refusal) => heard(Heard::Trouble(refusal.into())),
					}
					heard(Heard::Ended);
				});
			}
			Recorded::Nothing => heard(Heard::Ended),
			Recorded::Trouble(trouble) => {
				heard(Heard::Trouble(trouble));
				heard(Heard::Ended);
			}
		}
	})
}

fn record(done: impl FnOnce(Recorded) + 'static) -> bool {
	#[cfg(test)]
	{
		test::record(done)
	}
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	{
		browser::record(done)
	}
	#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web"))))]
	{
		let _ = done;
		false
	}
}

/// Stops recording and sends what was recorded.
pub(crate) fn stop() {
	#[cfg(test)]
	test::stop();
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	browser::stop(false);
}

/// Stops recording and sends nothing: the note was closed.
pub(crate) fn cancel() {
	#[cfg(test)]
	test::finish(Recorded::Nothing);
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	browser::stop(true);
}

/// `before`, then what was heard written as typed, with one space between.
pub(crate) fn after(before: &str, heard: &str) -> String {
	let heard = openbudget_intake::spoken::written(heard);
	match (before.trim_end(), heard.trim()) {
		("", heard) => heard.to_owned(),
		(before, "") => before.to_owned(),
		(before, heard) => format!("{before} {heard}"),
	}
}

#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
mod browser {
	//! `getUserMedia` and `MediaRecorder`, reached through `Reflect` so no
	//! extra browser bindings are needed.

	use std::cell::Cell;
	use std::cell::RefCell;
	use std::rc::Rc;

	use js_sys::Array;
	use js_sys::Function;
	use js_sys::Object;
	use js_sys::Promise;
	use js_sys::Reflect;
	use js_sys::Uint8Array;
	use wasm_bindgen::JsCast;
	use wasm_bindgen::JsValue;
	use wasm_bindgen::closure::Closure;
	use wasm_bindgen_futures::JsFuture;

	use openbudget_reader_client::MAX_AUDIO_SECONDS;

	use super::AudioType;
	use super::Recorded;
	use super::Trouble;

	/// Small enough for a minute to be about 240 KB, clear enough for speech.
	const BITS_PER_SECOND: f64 = 32_000.0;
	/// Formats in the order they are asked for: Chrome and Firefox take the
	/// first, Safari the second.
	const FORMATS: [&str; 3] = ["audio/webm;codecs=opus", "audio/mp4", "audio/ogg;codecs=opus"];

	type Done = Box<dyn FnOnce(Recorded)>;

	enum Running {
		/// Waiting for the microphone; `stop` asks it to end at once.
		Asking { stopped: bool },
		/// Recording, with its handlers kept alive with it.
		Recording {
			recorder: JsValue,
			/// Whether what is recorded is thrown away when it stops.
			discard: Rc<Cell<bool>>,
			_handlers: [Closure<dyn FnMut(JsValue)>; 2],
			_limit: Closure<dyn FnMut()>,
		},
	}

	thread_local! {
		static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
	}

	fn get(target: &JsValue, key: &str) -> JsValue {
		Reflect::get(target, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
	}

	fn set(target: &JsValue, key: &str, value: &JsValue) {
		let _ = Reflect::set(target, &JsValue::from_str(key), value);
	}

	fn call(target: &JsValue, method: &str, arguments: &[JsValue]) -> Option<JsValue> {
		let method = get(target, method).dyn_into::<Function>().ok()?;
		Reflect::apply(&method, target, &arguments.iter().collect::<Array>()).ok()
	}

	fn recorder_class() -> Option<Function> {
		get(&js_sys::global(), "MediaRecorder")
			.dyn_into::<Function>()
			.ok()
	}

	fn media_devices() -> Option<JsValue> {
		let navigator = get(&js_sys::global(), "navigator");
		let devices = get(&navigator, "mediaDevices");
		get(&devices, "getUserMedia")
			.is_function()
			.then_some(devices)
	}

	pub(super) fn supported() -> bool {
		recorder_class().is_some() && media_devices().is_some() && format().is_some()
	}

	/// The first format this browser records that the reader takes.
	fn format() -> Option<&'static str> {
		let class = recorder_class()?;
		FORMATS.into_iter().find(|format| {
			call(&class, "isTypeSupported", &[JsValue::from_str(format)])
				.and_then(|supported| supported.as_bool())
				.unwrap_or(false)
		})
	}

	pub(super) fn record(done: impl FnOnce(Recorded) + 'static) -> bool {
		stop(true);
		let (Some(class), Some(devices), Some(format)) = (recorder_class(), media_devices(), format())
		else {
			return false;
		};
		RUNNING.with_borrow_mut(|running| *running = Some(Running::Asking { stopped: false }));
		let done: Done = Box::new(done);
		wasm_bindgen_futures::spawn_local(async move {
			let constraints = Object::new();
			set(&constraints, "audio", &JsValue::TRUE);
			let Some(asked) = call(&devices, "getUserMedia", &[constraints.into()]) else {
				RUNNING.with_borrow_mut(Option::take);
				done(Recorded::Trouble(Trouble::Failed));
				return;
			};
			let stream = match JsFuture::from(Promise::from(asked)).await {
				Ok(stream) => stream,
				Err(error) => {
					RUNNING.with_borrow_mut(Option::take);
					let name = get(&error, "name").as_string().unwrap_or_default();
					done(Recorded::Trouble(match name.as_str() {
						"NotAllowedError" | "SecurityError" | "NotFoundError" | "NotReadableError" => {
							Trouble::Denied
						}
						_ => Trouble::Failed,
					}));
					return;
				}
			};
			// Stopped while the browser was asking: let the microphone go.
			let stopped = RUNNING.with_borrow(|running| {
				!matches!(running, Some(Running::Asking { stopped: false }))
			});
			if stopped {
				release(&stream);
				RUNNING.with_borrow_mut(Option::take);
				done(Recorded::Nothing);
				return;
			}
			start(&class, stream, format, done);
		});
		true
	}

	fn start(class: &Function, stream: JsValue, format: &'static str, done: Done) {
		let options = Object::new();
		set(&options, "mimeType", &JsValue::from_str(format));
		set(&options, "audioBitsPerSecond", &JsValue::from_f64(BITS_PER_SECOND));
		let arguments: Array = [stream.clone(), options.into()].into_iter().collect();
		let Ok(recorder) = Reflect::construct(class, &arguments) else {
			release(&stream);
			RUNNING.with_borrow_mut(Option::take);
			done(Recorded::Trouble(Trouble::Failed));
			return;
		};
		let done = Rc::new(RefCell::new(Some(done)));
		let discard = Rc::new(Cell::new(false));
		let chunks = Array::new();
		let on_data = {
			let chunks = chunks.clone();
			Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
				let data = get(&event, "data");
				if get(&data, "size").as_f64().unwrap_or(0.0) > 0.0 {
					chunks.push(&data);
				}
			})
		};
		let on_stop = {
			let recorder = recorder.clone();
			let done = done.clone();
			let discard = discard.clone();
			let stream = stream.clone();
			Closure::<dyn FnMut(JsValue)>::new(move |_| {
				release(&stream);
				let Some(done) = done.borrow_mut().take() else {
					return;
				};
				if discard.get() {
					let recorder = recorder.clone();
					wasm_bindgen_futures::spawn_local(async move {
						forget(&recorder);
						done(Recorded::Nothing);
					});
					return;
				}
				let kind = get(&recorder, "mimeType")
					.as_string()
					.and_then(|mime| AudioType::from_mime(&mime))
					.or_else(|| AudioType::from_mime(format));
				let chunks = chunks.clone();
				let recorder = recorder.clone();
				wasm_bindgen_futures::spawn_local(async move {
					let recorded = match kind {
						Some(kind) => {
							match audio(&chunks).await {
								Some(audio) if !audio.is_empty() => Recorded::Audio { kind, audio },
								Some(_) => Recorded::Nothing,
								None => Recorded::Trouble(Trouble::Failed),
							}
						}
						None => Recorded::Trouble(Trouble::Failed),
					};
					// The handlers go once the recording is handed on, and
					// never from inside one of them.
					forget(&recorder);
					done(recorded);
				});
			})
		};
		set(&recorder, "ondataavailable", on_data.as_ref());
		set(&recorder, "onstop", on_stop.as_ref());
		let limit = {
			let recorder = recorder.clone();
			Closure::<dyn FnMut()>::new(move || {
				if get(&recorder, "state").as_string().as_deref() == Some("recording") {
					call(&recorder, "stop", &[]);
				}
			})
		};
		let window = js_sys::global();
		call(
			&window,
			"setTimeout",
			&[
				limit.as_ref().clone(),
				JsValue::from_f64(f64::from(MAX_AUDIO_SECONDS) * 1000.0),
			],
		);
		if call(&recorder, "start", &[]).is_none() {
			release(&stream);
			RUNNING.with_borrow_mut(Option::take);
			if let Some(done) = done.borrow_mut().take() {
				done(Recorded::Trouble(Trouble::Failed));
			}
			return;
		}
		RUNNING.with_borrow_mut(|running| {
			*running = Some(Running::Recording {
				recorder,
				discard,
				_handlers: [on_data, on_stop],
				_limit: limit,
			});
		});
	}

	/// Lets `recorder` and its handlers go, unless another has started.
	fn forget(recorder: &JsValue) {
		RUNNING.with_borrow_mut(|running| {
			if matches!(running, Some(Running::Recording { recorder: current, .. }) if current == recorder)
			{
				running.take();
			}
		});
	}

	/// The recording's bytes, in one piece.
	async fn audio(chunks: &Array) -> Option<Vec<u8>> {
		let blob_class = get(&js_sys::global(), "Blob").dyn_into::<Function>().ok()?;
		let arguments: Array = [JsValue::from(chunks.clone())].into_iter().collect();
		let blob = Reflect::construct(&blob_class, &arguments).ok()?;
		let buffer = call(&blob, "arrayBuffer", &[])?;
		let buffer = JsFuture::from(Promise::from(buffer)).await.ok()?;
		Some(Uint8Array::new(&buffer).to_vec())
	}

	/// Lets the microphone go, so the browser stops showing it in use.
	fn release(stream: &JsValue) {
		if let Some(tracks) = call(stream, "getTracks", &[]) {
			for track in Array::from(&tracks).iter() {
				call(&track, "stop", &[]);
			}
		}
	}

	/// Stops recording; with `discarding`, what was recorded is not sent.
	pub(super) fn stop(discarding: bool) {
		// The recorder hands over what was recorded through `onstop`, which
		// lets the handlers go. Its `stop` is called after the borrow ends,
		// in case a browser calls `onstop` at once.
		let recorder = RUNNING.with_borrow_mut(|running| {
			match running {
				Some(Running::Asking { stopped }) => {
					*stopped = true;
					None
				}
				Some(Running::Recording {
					recorder, discard, ..
				}) => {
					discard.set(discard.get() || discarding);
					Some(recorder.clone())
				}
				None => None,
			}
		});
		if let Some(recorder) = recorder
			&& get(&recorder, "state").as_string().as_deref() == Some("recording")
		{
			call(&recorder, "stop", &[]);
		}
	}
}

#[cfg(test)]
pub(crate) mod test {
	//! A stand-in recorder: tests say whether the device can record, then
	//! hand over what it recorded.

	use std::cell::Cell;
	use std::cell::RefCell;

	use super::AudioType;
	use super::Recorded;

	type Done = Box<dyn FnOnce(Recorded)>;

	thread_local! {
		pub(super) static CAN_LISTEN: Cell<bool> = const { Cell::new(true) };
		static RECORDING: RefCell<Option<Done>> = RefCell::new(None);
	}

	pub(super) fn record(done: impl FnOnce(Recorded) + 'static) -> bool {
		if !CAN_LISTEN.with(Cell::get) {
			return false;
		}
		RECORDING.with_borrow_mut(|recording| *recording = Some(Box::new(done)));
		true
	}

	/// Stopping hands over a short recording, as a browser would.
	pub(super) fn stop() {
		finish(Recorded::Audio {
			kind: AudioType::Webm,
			audio: vec![0x1a, 0x45, 0xdf, 0xa3],
		});
	}

	/// Whether a test's recorder is recording.
	pub(crate) fn listening() -> bool {
		RECORDING.with_borrow(Option::is_some)
	}

	/// Says whether this device can record.
	pub(crate) fn set_can_listen(can: bool) {
		CAN_LISTEN.with(|cell| cell.set(can));
	}

	/// The recorder stops with `recorded`.
	pub(crate) fn finish(recorded: Recorded) {
		let done = RECORDING.with_borrow_mut(Option::take);
		if let Some(done) = done {
			done(recorded);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::Refusal;
	use super::Trouble;
	use super::after;

	#[test]
	fn what_is_heard_follows_what_was_written() {
		assert_eq!(after("", "Coffee four pounds fifty."), "Coffee £4.50");
		assert_eq!(after("coffee ", "four pounds fifty"), "coffee £4.50");
		assert_eq!(after("coffee", ""), "coffee");
	}

	#[test]
	fn every_refusal_says_what_to_do_about_a_note() {
		for (refusal, trouble) in [
			(Refusal::NotOn, Trouble::NotOn),
			(Refusal::NoPlan, Trouble::NoPlan),
			(Refusal::OwnKey, Trouble::OwnKey),
			(Refusal::UsedUp, Trouble::UsedUp),
			(Refusal::TooLarge, Trouble::TooLong),
			(Refusal::CantRead, Trouble::NoSpeech),
			(Refusal::Busy, Trouble::Busy),
			(Refusal::SignedOut, Trouble::SignedOut),
			(Refusal::Expired, Trouble::Failed),
			(Refusal::Failed, Trouble::Failed),
		] {
			assert_eq!(Trouble::from(refusal), trouble, "{refusal:?}");
			assert!(!trouble.message().is_empty());
		}
	}
}
