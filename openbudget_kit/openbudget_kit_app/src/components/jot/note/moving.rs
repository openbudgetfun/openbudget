//! Notes that move money: covering overspending, and moving an amount from
//! one category to another.
//!
//! The note works the move out from this month's Plan the way the Plan's
//! own Cover sheet does: one transfer per category, from Ready to assign or
//! from a category, written with the same calls. It lists every category
//! the move changes, before and after, and the same words are drawn on the
//! Plan behind it ([`Note::marks`]) until the move is made or put away.

use openbudget_intake::sentence::Reading;
use openbudget_intake::sentence::Source;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client::BudgetMonth;
use openbudget_serverpod_client::EnvelopeMonth;

use super::Act;
use super::Affected;
use super::Budget;
use super::Button;
use super::Edits;
use super::Field;
use super::Kind;
use super::Note;
use super::amount_name;
use super::pieces;
use super::slot;
use super::unknown;
use crate::components::plan_money::Transfer;
use crate::components::plan_table;
use crate::theme::MoneyState;

/// The note for a cover or a move. Any other reading is not one.
pub(super) fn note(reading: &Reading, edits: &Edits, budget: &Budget<'_>) -> Note {
	let Some(month) = budget.month.filter(|_| budget.ready) else {
		return Note::new(Kind::Waiting, En.jot_label_move()).words(En.jot_loading_names());
	};
	let plan = Plan::new(month);
	match reading {
		Reading::Cover(cover) => {
			let source = edits.source.clone().or_else(|| cover.source.clone());
			self::cover(&plan, cover.category.as_deref(), source, edits, budget)
		}
		Reading::Move(moving) => {
			let source = edits.source.clone().or_else(|| moving.from.clone());
			let minor = edits.amount.or(moving.minor);
			self::moving(&plan, minor, source, moving.to.as_deref(), budget)
		}
		_ => unknown(""),
	}
}

/// This month's figures, as the Plan shows them.
struct Plan<'a> {
	month: &'a BudgetMonth,
	rows: Vec<&'a EnvelopeMonth>,
}

impl<'a> Plan<'a> {
	fn new(month: &'a BudgetMonth) -> Self {
		Self {
			month,
			rows: plan_table::rows(month).collect(),
		}
	}

	fn currency(&self) -> &str {
		&self.month.currency_code
	}

	fn amount(&self, minor: i64) -> String {
		amount_name(minor, self.currency())
	}

	fn row(&self, id: &str) -> Option<&'a EnvelopeMonth> {
		self.rows
			.iter()
			.copied()
			.find(|row| row.envelope.id.as_deref() == Some(id))
	}

	/// The source as the Plan has it: a category it shows, else Ready to
	/// assign.
	fn source(&self, source: Option<Source>) -> Option<Source> {
		match source? {
			Source::Category(id) if self.row(&id).is_none() => Some(Source::ReadyToAssign),
			source => Some(source),
		}
	}

	fn name(&self, source: &Source) -> String {
		match source {
			Source::ReadyToAssign => En.jot_ready_to_assign().into(),
			Source::Category(id) => {
				self.row(id)
					.map(|row| row.envelope.name.clone())
					.unwrap_or_default()
			}
		}
	}

	fn has(&self, source: &Source) -> i64 {
		match source {
			Source::ReadyToAssign => self.month.summary.ready_to_assign_minor,
			Source::Category(id) => self.row(id).map_or(0, |row| row.available_minor),
		}
	}

	fn state(&self, source: &Source) -> MoneyState {
		match source {
			Source::ReadyToAssign => MoneyState::of_envelope(self.has(source), 0),
			Source::Category(id) => {
				self.row(id)
					.map_or(MoneyState::NothingLeft, plan_table::state)
			}
		}
	}

	/// Where covering `total` comes from when the sentence did not say:
	/// Ready to assign when it has enough, else the category with the most
	/// to spare that has enough, else Ready to assign anyway, which the note
	/// says is short.
	fn default_source(&self, total: i64, targets: &[&EnvelopeMonth]) -> Source {
		if self.month.summary.ready_to_assign_minor >= total {
			return Source::ReadyToAssign;
		}
		self.rows
			.iter()
			.filter(|row| row.available_minor >= total)
			.filter(|row| {
				!targets
					.iter()
					.any(|target| target.envelope.id == row.envelope.id)
			})
			.max_by_key(|row| row.available_minor)
			.and_then(|row| row.envelope.id.clone())
			.map_or(Source::ReadyToAssign, Source::Category)
	}

	/// The source's row on the note: what it has, and what it keeps.
	fn giving(&self, source: &Source, total: i64) -> Affected {
		let has = self.has(source);
		let keeps = has.saturating_sub(total);
		Affected {
			id: id_of(source),
			name: self.name(source),
			before: self.amount(has),
			before_state: self.state(source),
			after: self.amount(keeps),
			mark: (total > 0).then(|| En.jot_mark_gives(&self.amount(total), &self.amount(keeps))),
			ticked: None,
		}
	}

	/// What the note says about the source after the move: that it is
	/// short, or that its target will need more.
	fn source_line(&self, source: &Source, total: i64) -> (Option<String>, bool) {
		let has = self.has(source);
		if has < total {
			return (
				Some(En.jot_source_short(&self.name(source), &self.amount(has.max(0)))),
				true,
			);
		}
		let needs = match source {
			Source::Category(id) => {
				self.row(id)
					.filter(|row| row.goal.is_some())
					.map(|row| row.goal_underfunded_minor.saturating_add(total))
					.filter(|needs| *needs > 0)
			}
			Source::ReadyToAssign => None,
		};
		(
			needs.map(|needs| En.jot_source_needs(&self.name(source), &self.amount(needs))),
			false,
		)
	}
}

fn id_of(source: &Source) -> Option<String> {
	match source {
		Source::ReadyToAssign => None,
		Source::Category(id) => Some(id.clone()),
	}
}

/// Says that the move is drawn on the Plan, or that the Plan opens to show
/// it.
fn marked(budget: &Budget<'_>) -> &'static str {
	match (budget.plan, budget.phone) {
		(true, false) => En.jot_marked_on_plan(),
		(true, true) => En.jot_marked_on_plan_phone(),
		(false, _) => En.jot_shown_on_plan(),
	}
}

fn cant(sentence: impl Into<String>) -> Note {
	Note::new(Kind::Cant, En.jot_label_move()).words(sentence)
}

fn cover(
	plan: &Plan<'_>,
	category: Option<&str>,
	source: Option<Source>,
	edits: &Edits,
	budget: &Budget<'_>,
) -> Note {
	let mut targets: Vec<&EnvelopeMonth> = match category {
		Some(id) => {
			let Some(row) = plan.row(id) else {
				return cant(En.jot_nothing_overspent());
			};
			if row.available_minor >= 0 {
				return cant(
					En.jot_not_overspent(&row.envelope.name, &plan.amount(row.available_minor)),
				);
			}
			vec![row]
		}
		None => {
			plan.rows
				.iter()
				.copied()
				.filter(|row| row.available_minor < 0)
				.collect()
		}
	};
	let source = plan.source(source);
	if let Some(Source::Category(id)) = &source {
		targets.retain(|row| row.envelope.id.as_deref() != Some(id.as_str()));
	}
	if targets.is_empty() {
		return cant(En.jot_nothing_overspent()).line(En.jot_nothing_overspent_then());
	}
	let ticked = |row: &EnvelopeMonth| {
		row.envelope
			.id
			.as_ref()
			.is_some_and(|id| !edits.skipped.contains(id))
	};
	let covering = |row: &EnvelopeMonth| row.available_minor.saturating_neg();
	let total = targets
		.iter()
		.filter(|row| ticked(row))
		.map(|row| covering(row))
		.fold(0_i64, i64::saturating_add);
	let source = source.unwrap_or_else(|| plan.default_source(total, &targets));
	let source_name = plan.name(&source);
	let from = id_of(&source);

	let several = targets.len() > 1;
	let mut affected: Vec<Affected> = targets
		.iter()
		.map(|row| {
			let on = ticked(row);
			let after = if on { 0 } else { row.available_minor };
			Affected {
				id: row.envelope.id.clone(),
				name: row.envelope.name.clone(),
				before: plan.amount(row.available_minor),
				before_state: plan_table::state(row),
				after: plan.amount(after),
				mark: on.then(|| En.jot_mark_covered(&plan.amount(after))),
				ticked: several.then_some(on),
			}
		})
		.collect();
	affected.push(plan.giving(&source, total));
	let moves: Vec<Transfer> = targets
		.iter()
		.filter(|row| ticked(row))
		.map(|row| {
			Transfer {
				from: from.clone(),
				to: row.envelope.id.clone(),
				minor: covering(row),
			}
		})
		.collect();

	let mut note = Note::new(Kind::Move, En.jot_label_move());
	let (sentence, label) = if several {
		(
			pieces(
				&En.jot_cover_all(targets.len() as i64, &slot(0), &slot(1)),
				&[
					(Some(Field::Source), source_name.clone()),
					(None, plan.amount(total)),
				],
			),
			En.jot_covered_label(moves.len() as i64, &source_name),
		)
	} else {
		let name = &targets[0].envelope.name;
		(
			pieces(
				&En.jot_cover_one(&slot(0), &slot(1), &slot(2)),
				&[
					(None, name.clone()),
					(None, plan.amount(total)),
					(Some(Field::Source), source_name.clone()),
				],
			),
			En.jot_covered_one_label(&plan.amount(total), name, &source_name),
		)
	};
	note.sentence = sentence;
	note.affected = affected;
	let (line, short) = plan.source_line(&source, total);
	note.lines.extend(line.clone());
	note.lines.push(marked(budget).into());
	let reason = if total == 0 {
		Some(En.jot_tick_one().to_owned())
	} else if short {
		line
	} else {
		None
	};
	note.primary = Some(Button {
		label: En.jot_move_button(&plan.amount(total)),
		act: Act::Move {
			month: plan.month.month,
			label,
			moves,
		},
		reason,
	});
	note.source = Some(source);
	note.quiet.push(Button::new(En.jot_not_now(), Act::Close));
	note
}

fn moving(
	plan: &Plan<'_>,
	minor: Option<i64>,
	source: Option<Source>,
	to: Option<&str>,
	budget: &Budget<'_>,
) -> Note {
	let Some(minor) = minor.filter(|minor| *minor > 0) else {
		return cant(En.jot_move_how_much());
	};
	let Some(to) = to.and_then(|id| plan.row(id)) else {
		return cant(En.jot_move_where());
	};
	let source = plan.source(source).unwrap_or(Source::ReadyToAssign);
	if id_of(&source) == to.envelope.id {
		return cant(En.jot_move_same(&to.envelope.name));
	}
	let source_name = plan.name(&source);
	let amount = plan.amount(minor);
	let gets = to.available_minor.saturating_add(minor);
	let affected = vec![
		plan.giving(&source, minor),
		Affected {
			id: to.envelope.id.clone(),
			name: to.envelope.name.clone(),
			before: plan.amount(to.available_minor),
			before_state: plan_table::state(to),
			after: plan.amount(gets),
			mark: Some(En.jot_mark_gets(&amount, &plan.amount(gets))),
			ticked: None,
		},
	];
	let mut note = Note::new(Kind::Move, En.jot_label_move());
	note.sentence = pieces(
		&En.jot_move_sentence(&slot(0), &slot(1), &slot(2)),
		&[
			(None, amount.clone()),
			(Some(Field::Source), source_name.clone()),
			(None, to.envelope.name.clone()),
		],
	);
	note.affected = affected;
	let (line, short) = plan.source_line(&source, minor);
	note.lines.extend(line.clone());
	note.lines.push(marked(budget).into());
	note.primary = Some(Button {
		label: En.jot_move_button(&amount),
		act: Act::Move {
			month: plan.month.month,
			label: En.jot_moved_label(&amount, &source_name, &to.envelope.name),
			moves: vec![Transfer {
				from: id_of(&source),
				to: to.envelope.id.clone(),
				minor,
			}],
		},
		reason: short.then_some(line).flatten(),
	});
	note.source = Some(source);
	note.quiet.push(Button::new(En.jot_not_now(), Act::Close));
	note
}

/// The places money can come from, for the source's chooser: Ready to
/// assign, then the categories with the most to spare.
pub(crate) fn sources(month: &BudgetMonth) -> Vec<(Source, String)> {
	let mut rows: Vec<&EnvelopeMonth> = plan_table::rows(month)
		.filter(|row| row.available_minor > 0)
		.collect();
	rows.sort_by_key(|row| std::cmp::Reverse(row.available_minor));
	std::iter::once((Source::ReadyToAssign, En.jot_ready_to_assign().to_owned()))
		.chain(rows.into_iter().filter_map(|row| {
			Some((
				Source::Category(row.envelope.id.clone()?),
				row.envelope.name.clone(),
			))
		}))
		.collect()
}
