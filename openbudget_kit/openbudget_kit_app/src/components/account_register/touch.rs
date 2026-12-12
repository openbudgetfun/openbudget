//! Browser pointer delivery for the compact register.

use std::cell::OnceCell;
use std::cell::RefCell;

use openbudget_serverpod_client::TransactionStatus;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use super::table::Ledger;

struct Contact {
	row: String,
	pointer: i32,
	x: i32,
	y: i32,
	started: f64,
}

thread_local! {
	static REGISTER: RefCell<Option<Ledger>> = const { RefCell::new(None) };
	static CONTACT: RefCell<Option<Contact>> = const { RefCell::new(None) };
	static CONSUMED: RefCell<Option<i32>> = const { RefCell::new(None) };
	static LISTENERS: OnceCell<[Closure<dyn FnMut(web_sys::Event)>; 4]> = const { OnceCell::new() };
	static CLICK: OnceCell<Closure<dyn FnMut(web_sys::Event)>> = const { OnceCell::new() };
}

fn listen_window(
	name: &'static str,
	cb: impl FnMut(web_sys::Event) + 'static,
) -> Closure<dyn FnMut(web_sys::Event)> {
	let listener = Closure::<dyn FnMut(web_sys::Event)>::new(cb);
	if let Some(window) = web_sys::window() {
		let _ = window.add_event_listener_with_callback(name, listener.as_ref().unchecked_ref());
	}
	listener
}

pub(super) fn install(ledger: &Ledger) {
	REGISTER.replace((!ledger.wide && ledger.writable()).then(|| ledger.clone()));
	CLICK.with(|click| {
		click.get_or_init(|| {
			let listener = Closure::<dyn FnMut(_)>::new(suppress_click);
			if let Some(window) = web_sys::window() {
				let _ = window.add_event_listener_with_callback_and_bool(
					"click",
					listener.as_ref().unchecked_ref(),
					true,
				);
			}
			listener
		});
	});
	LISTENERS.with(|listeners| {
		listeners.get_or_init(|| {
			[
				listen_window("pointerdown", begin),
				listen_window("pointermove", moved),
				listen_window("pointerup", end),
				listen_window("pointercancel", |_| {
					CONTACT.take();
				}),
			]
		});
	});
}

fn current() -> Option<Ledger> {
	let ledger = REGISTER.with_borrow(Clone::clone)?;
	let active = ledger.ctx.navigation.current();
	(active == ledger.ctx.route.clone().into() && ledger.ctx.route.sheet.is_none())
		.then_some(ledger)
}

fn begin(event: web_sys::Event) {
	CONSUMED.take();
	let Some(pointer) = event.dyn_ref::<web_sys::PointerEvent>() else {
		return;
	};
	if pointer.pointer_type() != "touch" || !pointer.is_primary() || current().is_none() {
		return;
	}
	let Some(target) = pointer
		.target()
		.and_then(|target| target.dyn_into::<web_sys::Element>().ok())
	else {
		return;
	};
	if target
		.closest("button,input,textarea,a")
		.ok()
		.flatten()
		.is_some()
	{
		return;
	}
	let Some(element) = target
		.closest("[data-testid^=register-row-]")
		.ok()
		.flatten()
	else {
		return;
	};
	let id = element.id();
	let Some(row) = id.strip_prefix("register-row-") else {
		return;
	};
	CONTACT.replace(Some(Contact {
		row: row.to_owned(),
		pointer: pointer.pointer_id(),
		x: pointer.client_x(),
		y: pointer.client_y(),
		started: js_sys::Date::now(),
	}));
}

fn moved(event: web_sys::Event) {
	let Some(pointer) = event.dyn_ref::<web_sys::PointerEvent>() else {
		return;
	};
	CONTACT.with_borrow_mut(|contact| {
		if let Some(active) = contact
			&& active.pointer == pointer.pointer_id()
		{
			let dx = (pointer.client_x() - active.x).abs();
			let dy = (pointer.client_y() - active.y).abs();
			if dy > 18 && dy > dx {
				*contact = None;
			}
		}
	});
}

fn end(event: web_sys::Event) {
	let Some(pointer) = event.dyn_ref::<web_sys::PointerEvent>() else {
		return;
	};
	let Some(contact) = CONTACT
		.take()
		.filter(|contact| contact.pointer == pointer.pointer_id())
	else {
		return;
	};
	let Some(ledger) = current() else { return };
	let dx = pointer.client_x() - contact.x;
	let dy = pointer.client_y() - contact.y;
	let now = js_sys::Date::now();
	if dx.abs() <= 9 && dy.abs() <= 9 && now - contact.started >= 500.0 {
		CONSUMED.replace(Some(contact.pointer));
		ledger.check(&contact.row, false);
		return;
	}
	if dx.abs() < 72 || dx.abs() <= dy.abs() * 2 {
		return;
	}
	let Some(row) = ledger
		.rows()
		.into_iter()
		.find(|row| row.transaction.id.as_ref() == Some(&contact.row))
	else {
		return;
	};
	if super::selection::locked(&row) || ledger.busy() {
		return;
	}
	CONSUMED.replace(Some(contact.pointer));
	if dx < 0 {
		ledger.remove(&row);
	} else if row.transaction.status != Some(TransactionStatus::Cleared) {
		ledger.toggle_clear(&row);
	}
}

fn suppress_click(event: web_sys::Event) {
	let from_gesture = event
		.dyn_ref::<web_sys::PointerEvent>()
		.is_some_and(|click| CONSUMED.with_borrow(|id| *id == Some(click.pointer_id())));
	if from_gesture {
		// A new bulk bar can shift a different row under the touch before the browser clicks.
		CONSUMED.take();
		event.prevent_default();
		event.stop_immediate_propagation();
	}
}
