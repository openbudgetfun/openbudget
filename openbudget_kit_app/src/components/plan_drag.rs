//! DOM pointer capture for the browser renderer. The guest wire does not
//! currently transmit native gesture attachments or expose row hit geometry.

use std::cell::RefCell;

use js_sys::Array;
use leptoskit::prelude::*;
use openbudget_money::currency_decimals_for_code;
use openbudget_api::BudgetMonth;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;

use crate::components::balances::budget_amount;
use crate::components::ledger_icons::Icon;
use crate::components::plan_money::Change;
use crate::components::plan_money::Money;
use crate::components::plan_money::Transfer;
use crate::components::plan_money::find_row;
use crate::components::plan_table;
use crate::theme::*;

type DropMoney = Closure<dyn FnMut(String, String, f64)>;

thread_local! {
	static DROP: RefCell<Option<DropMoney>> = const { RefCell::new(None) };
	static LAST_CONFIG_HASH: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

fn fnv1a_step(mut h: u64, bytes: &[u8]) -> u64 {
	for &b in bytes {
		h ^= u64::from(b);
		h = h.wrapping_mul(0x0000_0100_0000_01B3);
	}
	h
}

fn config_fingerprint(month: &BudgetMonth, enabled: bool) -> u64 {
	let mut h: u64 = 0xcbf2_9ce4_8422_2325;
	h = fnv1a_step(h, month.entity_id.as_bytes());
	h = fnv1a_step(h, &month.month.to_le_bytes());
	h = fnv1a_step(h, month.currency_code.as_bytes());
	h = fnv1a_step(h, &[u8::from(enabled)]);
	h = fnv1a_step(h, &month.summary.ready_to_assign_minor.to_le_bytes());
	for row in plan_table::rows(month) {
		if let Some(id) = &row.envelope.id {
			h = fnv1a_step(h, id.as_bytes());
			h = fnv1a_step(h, &[0xff]);
			h = fnv1a_step(h, row.envelope.name.as_bytes());
			h = fnv1a_step(h, &row.available_minor.to_le_bytes());
			h = fnv1a_step(h, &row.goal_underfunded_minor.to_le_bytes());
		}
	}
	h
}

pub(crate) fn token() -> Element {
	View()
		.test_id("plan-drag-token")
		.role(leptoskit::native::Role::Group)
		.aria_label("Drag money onto a category. Select a category and press equals to fill it, or Enter to type an amount.")
		.class("relative min-h-[44px] min-w-0 max-w-full flex-row items-center justify-center gap-2 rounded-lg border-2 px-3 py-1")
		.class(crate::theme::BORDER_BALLPOINT)
		.class(crate::theme::BG_SELECT)
		.class(crate::theme::TEXT_BALLPOINT)
		.child(Icon::Move.draw("size-4 shrink-0", BALLPOINT))
		.child(Text("Drag onto a category").class(BODY).class("min-w-0 shrink text-[0.8125rem] font-semibold min-[600px]:text-sm"))
}

pub(crate) fn configure(month: &BudgetMonth, money: &Money) {
	let enabled = !money.blocked();
	let fp = config_fingerprint(month, enabled);
	if LAST_CONFIG_HASH.get() == Some(fp) && DROP.with(|drop| drop.borrow().is_some()) {
		return;
	}
	let rows = Array::new();
	for row in plan_table::rows(month) {
		if let Some(id) = &row.envelope.id {
			rows.push(&Array::of4(
				&JsValue::from_str(id),
				&JsValue::from_str(&row.envelope.name),
				&JsValue::from_f64(row.available_minor as f64),
				&JsValue::from_f64(row.goal_underfunded_minor as f64),
			));
		}
	}
	let month = month.clone();
	let money = money.clone();
	let scope = format!("{}/{}", month.entity_id, month.month);
	let ready = month.summary.ready_to_assign_minor;
	let currency = month.currency_code.clone();
	let code = currency.clone();
	let callback = Closure::new(move |from: String, to: String, minor: f64| {
		let origin = if from.is_empty() {
			None
		} else {
			find_row(&month, &from)
		};
		let Some(destination) = find_row(&month, &to) else {
			return;
		};
		let maximum = origin.map_or(ready, |row| row.available_minor);
		let minor = minor as i64;
		if from == to || minor <= 0 || minor > maximum || (!from.is_empty() && origin.is_none()) {
			return;
		}
		let transfer = Transfer {
			from: origin.and_then(|row| row.envelope.id.clone()),
			to: Some(to),
			minor,
		};
		if let Some(origin) = origin {
			money.apply(Change {
				label: format!(
					"Moved {} from {} to {}",
					budget_amount(minor, &code),
					origin.envelope.name,
					destination.envelope.name
				),
				moves: vec![transfer],
			});
		} else {
			money.assign(&destination.envelope.name, transfer);
		}
	});
	configure_plan_drag(
		&scope,
		enabled,
		ready as f64,
		f64::from(currency_decimals_for_code(&currency)),
		&currency,
		&rows,
		callback.as_ref().unchecked_ref(),
	);
	DROP.set(Some(callback));
	LAST_CONFIG_HASH.set(Some(fp));
}

// The JS owns viewport coordinates only. A release goes through Money like
// every other write, and the portable ledger continues to own its layout.
#[wasm_bindgen(inline_js = r#"
let options, held, drag, frame, announcement;
const token = '[data-testid="plan-drag-token"]';
const page = '[data-testid="plan-scroll"]';
const columns = '[data-testid="plan-columns"]';
const rowSelector = '[data-testid^="plan-row-"]';
const barSelector = '[data-testid^="plan-bar-"]';
const marker = '[data-testid="plan-ready"] [data-testid^="money-"]';
const selectorId = (element, prefix) => element?.getAttribute('data-testid')?.slice(prefix.length);
const say = text => { if (announcement) announcement.textContent = text; };
const amount = minor => options.format.format(minor / options.unit);
const tick = ms => { if (drag?.touch) navigator.vibrate?.(ms); };
const shape = document.createElementNS.bind(document, 'http://www.w3.org/2000/svg');

export function configure_plan_drag(scope, enabled, ready, decimals, currency, rows, release) {
	if (!announcement) {
		announcement = document.createElement('div');
		announcement.setAttribute('aria-live','polite');
		announcement.setAttribute('data-testid','plan-drag-announcement');
		Object.assign(announcement.style,{position:'absolute',top:'0',width:'1px',height:'1px',overflow:'hidden'});
		document.body.append(announcement);
	}
	const signature = JSON.stringify([scope, enabled, ready, rows]);
	if (drag && options.signature !== signature) finish(false);
	options = {
		signature, enabled, ready, release, unit: 10 ** decimals,
		format: new Intl.NumberFormat('en-GB', { style: 'currency', currency }),
		rows: new Map(rows.map(([id, name, available, short]) => [id, {name, available, short}])),
	};
}

function start(source, event) {
	const sourceRow = options.rows.get(source);
	const max = source ? sourceRow?.available : options.ready;
	if (!max || max <= 0) return;
	const ghost = document.createElement('div');
	ghost.setAttribute('aria-hidden', 'true');
	Object.assign(ghost.style, {
		position:'fixed', top:'0', left:'0', pointerEvents:'none', zIndex:'3002',
		color:'var(--budget-focus)', background:'var(--budget-focus-gap)',
		padding:'.5rem .7rem', border:'1px solid currentColor', borderRadius:'.5rem',
		font:'inherit', whiteSpace:'nowrap',
	});
	const ink = shape('svg');
	ink.setAttribute('aria-hidden', 'true');
	ink.setAttribute('viewBox','0 0 100 10');
	ink.setAttribute('preserveAspectRatio','none');
	Object.assign(ink.style, {position:'fixed',pointerEvents:'none',zIndex:'3001',overflow:'visible'});
	const hint = document.createElement('div');
	hint.setAttribute('aria-hidden','true');
	Object.assign(hint.style, {
		position:'fixed', pointerEvents:'none', zIndex:'3001',
		color:'var(--budget-focus)', background:'var(--budget-focus-gap)',
		fontFamily:'var(--figures)', fontSize:'.8rem', padding:'.12rem .3rem',
	});
	document.body.append(ink, hint, ghost);
	drag = {
		id:event.pointerId, source, max, touch:event.pointerType==='touch', ghost, ink, hint,
		x:event.clientX, y:event.clientY, precision:event.shiftKey, sum:0, edgeSince:0,
	};
	const toast = document.querySelector('[data-testid="plan-toast"]');
	if (toast) toast.style.visibility = 'hidden';
	tick(10);
	say(source ? 'Pour from '+sourceRow.name+'. Drop it on a category.' : 'Picked up '+amount(max)+'. Drop it on a category.');
	frame = requestAnimationFrame(paint);
}

function hit() {
	const hit = document.elementFromPoint(drag.x, drag.y);
	const row = hit?.closest(rowSelector);
	const id = selectorId(row, 'plan-row-');
	const bar = row?.querySelector(barSelector);
	if (!bar || !id || drag.source === id || !options.rows.has(id)) return;
	const box = bar.getBoundingClientRect();
	if (!box.width) return;
	return {id, bar:box, row:options.rows.get(id)};
}

function paint(now) {
	if (!drag) return;
	const pane = document.querySelector(page);
	if (!pane) return finish(false);
	const bounds = pane.getBoundingClientRect();
	// Headings stuck at the top cover the rows there, so the edge that
	// scrolls up is measured from below them.
	const head = pane.querySelector(columns)?.getBoundingClientRect();
	const top = head?.height && head.top <= bounds.top+1 ? Math.max(bounds.top, head.bottom) : bounds.top;
	const edge = drag.touch ? 44 : 56;
	let dir = 0;
	if (drag.x >= bounds.left && drag.x <= bounds.right) {
		if (drag.y >= bounds.top && drag.y < top+edge) dir = -1;
		else if (drag.y <= bounds.bottom && drag.y > bounds.bottom-edge) dir = 1;
	}
	if (dir !== drag.edgeDir) { drag.edgeSince = now; drag.edgeDir = dir; }
	if (dir && now-drag.edgeSince >= 350) pane.scrollTop += dir*5;
	draw();
	frame = requestAnimationFrame(paint);
}

function draw() {
	const {x,y,ghost,ink,hint,max,touch} = drag;
	ghost.style.transform = 'translate('+Math.max(0,Math.min(x+(touch?-40:16),innerWidth-ghost.offsetWidth))+'px,'+
		Math.max(0,Math.min(y+(touch?-84:18),innerHeight-ghost.offsetHeight))+'px)';
	const target = hit();
	drag.target = target?.id;
	drag.sum = 0;
	ink.style.display = hint.style.display = target ? '' : 'none';
	let snap = '';
	if (target) {
		const {row,bar} = target;
		const scale = row.short>0 ? row.short : max;
		const fraction = Math.max(0, Math.min(1.3, (x-bar.left)/bar.width));
		const raw = scale*fraction;
		const overspend = Math.max(0,-row.available);
		const tolerance = Math.max(scale*8/bar.width,1);
		const snaps = [[row.short,'At target'],[overspend,'Covers the overspending'],[max,'All of it']];
		const nearest = snaps.filter(([value]) => value>0 && value<=max && Math.abs(value-raw)<=tolerance)
			.sort((a,b) => Math.abs(a[0]-raw)-Math.abs(b[0]-raw))[0];
		const step = drag.precision ? 1 : options.unit;
		drag.sum = Math.max(0,Math.min(max,nearest?.[0] ?? Math.round(raw/step)*step));
		snap = nearest?.[1] || '';
		const end = Math.min(130,100*drag.sum/scale);
		const previous = drag.end;
		drag.end = end;
		if (previous !== end) {
			ink.replaceChildren();
			const fill = shape('path');
			let path = '';
			for (let t=0;t<end;t+=2.4) path += 'M'+t+' 8 l'+Math.min(1.7,end-t)+' -6 ';
			path += 'M'+end+' 0 V10';
			fill.setAttribute('d',path);
			fill.setAttribute('stroke','var(--budget-focus)');
			fill.setAttribute('vector-effect','non-scaling-stroke');
			fill.setAttribute('stroke-width','1.25');
			ink.append(fill);
		}
		Object.assign(ink.style,{left:bar.left+'px',top:(bar.top-1)+'px',width:bar.width+'px',height:(bar.height+2)+'px'});
		hint.textContent = '+'+amount(drag.sum)+' → '+amount(row.available+drag.sum);
		Object.assign(hint.style,{left:Math.max(0,Math.min(bar.left,innerWidth-hint.offsetWidth))+'px',top:(bar.bottom+2)+'px'});
	}
	if (snap && snap !== drag.snap) { say(snap); tick(6); }
	drag.snap = snap;
	ghost.textContent = drag.source ? 'Pour from '+options.rows.get(drag.source).name : amount(max-drag.sum);
	if (!drag.source) {
		// The renderer retains its plain Text node. Replacing it with
		// textContent would also detach the next optimistic update.
		const figure = document.querySelector(marker)?.lastElementChild;
		const text = figure && Array.from(figure.childNodes).find(node => node.nodeType===Node.TEXT_NODE);
		if (text && !drag.original) drag.original = {text, value:text.nodeValue};
		if (text) text.nodeValue = amount(max-drag.sum);
	}
	countdown(!drag.source && target ? amount(drag.sum)+' leaving Ready to assign' : '');
}

function countdown(message) {
	const label = document.querySelector('[data-testid="plan-drag-countdown"]');
	const explanation = document.querySelector('[data-testid="plan-ready-explanation"]');
	if (label) {
		label.textContent = message;
		label.style.display = message ? 'block' : '';
	}
	if (explanation) explanation.style.visibility = message ? 'hidden' : '';
}

function finish(commit) {
	if (held) { clearTimeout(held.timer); held = null; }
	if (!drag) return;
	cancelAnimationFrame(frame);
	tick(8);
	const {source,target,sum,ghost,ink,hint,original} = drag;
	ghost.remove(); ink.remove(); hint.remove();
	if (original) original.text.nodeValue = original.value;
	countdown('');
	const toast = document.querySelector('[data-testid="plan-toast"]');
	if (toast) toast.style.visibility='';
	drag = null;
	if (commit && target && sum > 0) options.release(source,target,sum);
	else say('Put back. Nothing changed.');
}

document.addEventListener('pointerdown', event => {
	if (!options?.enabled || drag || !event.isPrimary || event.button!==0) return;
	if (event.target.closest(token)) {
		event.preventDefault();
		start('', event);
		return;
	}
	const source = selectorId(event.target.closest(barSelector), 'plan-bar-');
	if (!source || !(options.rows.get(source)?.available > 0)) return;
	held = {source,event};
	if (event.pointerType==='touch') held.timer=setTimeout(() => {
		if (held) { start(source,event); held=null; }
	},380);
},true);
document.addEventListener('pointermove', event => {
	if (held?.event.pointerId === event.pointerId) {
		const distance = Math.hypot(event.clientX-held.event.clientX,event.clientY-held.event.clientY);
		if (event.pointerType!=='touch' && distance>6) { start(held.source,event); held=null; }
		else if (distance>8) { clearTimeout(held.timer); held=null; }
	}
	if (drag?.id!==event.pointerId) return;
	drag.x=event.clientX; drag.y=event.clientY; drag.precision=event.shiftKey;
	if (event.cancelable) event.preventDefault();
},true);
document.addEventListener('touchmove', event => {
	if (drag?.touch && event.cancelable) event.preventDefault();
},{capture:true, passive:false});
document.addEventListener('pointerup', event => {
	if (drag?.id===event.pointerId) {
		drag.x=event.clientX; drag.y=event.clientY; draw();
		event.preventDefault(); event.stopImmediatePropagation();
		const block = event => { event.preventDefault(); event.stopImmediatePropagation(); };
		document.addEventListener('click',block,{once:true,capture:true});
		setTimeout(() => document.removeEventListener('click',block,true),0);
		finish(true);
	} else if (held?.event.pointerId===event.pointerId) finish(false);
},true);
document.addEventListener('pointercancel', event => {
	if (held?.event.pointerId===event.pointerId || drag?.id===event.pointerId) finish(false);
},true);
document.addEventListener('keydown', event => {
	if (event.key==='Escape' && drag) { event.preventDefault(); event.stopImmediatePropagation(); finish(false); }
},true);
document.addEventListener('contextmenu', event => {
	if (drag?.touch) event.preventDefault();
},true);
// The month and its banner stay above the page's scroller, so a wheel over
// them is passed on to it: it moves the page wherever the pointer is.
document.addEventListener('wheel', event => {
	if (event.defaultPrevented || event.ctrlKey || event.shiftKey || !event.deltaY) return;
	const pane = event.target.closest?.('[data-testid="plan-content"]')?.querySelector(page);
	if (!pane || pane.contains(event.target)) return;
	const unit = [1, 16, pane.clientHeight][event.deltaMode];
	pane.scrollBy({top:event.deltaY*unit, behavior:'instant'});
	event.preventDefault();
},{passive:false});
"#)]
extern "C" {
	fn configure_plan_drag(
		scope: &str,
		enabled: bool,
		ready: f64,
		decimals: f64,
		currency: &str,
		rows: &Array,
		release: &js_sys::Function,
	);
}
