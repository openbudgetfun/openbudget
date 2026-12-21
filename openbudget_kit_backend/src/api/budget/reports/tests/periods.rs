use super::*;

fn points(g: &str, a: &str, b: &str) -> Result<Vec<Day>> {
	worth::periods(&json!({"granularity":g,"fromDate":a,"toDate":b}))
}
macro_rules! dates {
	($name:ident, $g:literal, $a:literal, $b:literal, $($expected:literal),+) => {
		#[test]
		fn $name() {
			assert_eq!(points($g, $a, $b).unwrap(), [$(day($expected)),+]);
		}
	};
}

dates!(
	leap_day,
	"day",
	"2024-02-28",
	"2024-03-01",
	"2024-02-28",
	"2024-02-29",
	"2024-03-01"
);
dates!(one_day, "day", "2026-12-31", "2026-12-31", "2026-12-31");
dates!(
	sundays_and_end,
	"week",
	"2024-01-01",
	"2024-01-20",
	"2024-01-07",
	"2024-01-14",
	"2024-01-20"
);
dates!(
	sunday_once,
	"week",
	"2024-01-08",
	"2024-01-14",
	"2024-01-14"
);
dates!(no_sunday, "week", "2024-01-03", "2024-01-06", "2024-01-06");
dates!(
	leap_month,
	"month",
	"2024-01-15",
	"2024-03-31",
	"2024-01-31",
	"2024-02-29",
	"2024-03-31"
);
dates!(
	partial_final_month,
	"month",
	"2024-01-31",
	"2024-02-15",
	"2024-01-31",
	"2024-02-15"
);
dates!(
	month_end_once,
	"month",
	"2023-11-30",
	"2024-01-31",
	"2023-11-30",
	"2023-12-31",
	"2024-01-31"
);
#[test]
fn day_limit() {
	assert_eq!(points("day", "2024-01-01", "2024-04-02").unwrap().len(), 93);
	assert_eq!(
		points("day", "2024-01-01", "2024-04-03").unwrap_err().code,
		"ValidationException"
	)
}
#[test]
fn week_limit() {
	assert!(
		!points("week", "2024-02-29", "2026-02-28")
			.unwrap()
			.is_empty()
	);
	assert_eq!(
		points("week", "2024-02-29", "2026-03-01").unwrap_err().code,
		"ValidationException"
	)
}
#[test]
fn month_limit() {
	assert_eq!(
		points("month", "2020-01-01", "2053-04-30").unwrap().len(),
		400
	);
	assert_eq!(
		points("month", "2020-01-01", "2053-05-01")
			.unwrap_err()
			.code,
		"ValidationException"
	)
}
#[test]
fn reversed() {
	assert_eq!(
		points("month", "2024-02-01", "2024-01-31")
			.unwrap_err()
			.code,
		"ValidationException"
	)
}
#[test]
fn non_civil() {
	assert_eq!(
		points("month", "2024-01-01T12:00:00Z", "2024-01-31")
			.unwrap_err()
			.code,
		"ValidationException"
	)
}
#[test]
fn outside_years() {
	assert_eq!(
		points("month", "1899-12-31", "1900-01-31")
			.unwrap_err()
			.code,
		"ValidationException"
	)
}
