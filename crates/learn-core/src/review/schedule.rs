//! Programación del repaso por cajas fijas (lógica pura).

use time::{Date, Duration};

use super::Grade;

/// Días hasta el próximo repaso tras subir a la caja 1..=5.
pub const INTERVALS_DAYS: [i64; 5] = [1, 3, 7, 16, 35];
pub const MAX_LEVEL: u8 = 5;

/// Nueva caja y fecha del próximo repaso tras calificar un concepto que
/// estaba en la caja `level`.
pub fn schedule(level: u8, grade: Grade, today: Date) -> (u8, Date) {
    let new_level = match grade {
        Grade::Again => 0,
        Grade::Good => level.saturating_add(1).min(MAX_LEVEL),
        Grade::Easy => level.saturating_add(2).min(MAX_LEVEL),
    };
    let days = match new_level {
        0 => 1,
        n => INTERVALS_DAYS[usize::from(n) - 1],
    };
    (new_level, today.saturating_add(Duration::days(days)))
}

/// La fecha local del equipo; el día cambia a medianoche local.
pub fn local_today() -> Date {
    use chrono::Datelike;
    let d = chrono::Local::now().date_naive();
    let month = time::Month::try_from(d.month() as u8).expect("chrono da meses de 1 a 12");
    Date::from_calendar_date(d.year(), month, d.day() as u8)
        .expect("chrono da fechas de calendario válidas")
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    const TODAY: Date = date!(2026 - 12 - 01);

    #[test]
    fn schedules_every_case() {
        let cases = [
            (0, Grade::Again, 0, date!(2026 - 12 - 02)),
            (3, Grade::Again, 0, date!(2026 - 12 - 02)),
            (0, Grade::Good, 1, date!(2026 - 12 - 02)),
            (1, Grade::Good, 2, date!(2026 - 12 - 04)),
            (4, Grade::Good, 5, date!(2027 - 01 - 05)),
            (5, Grade::Good, 5, date!(2027 - 01 - 05)),
            (0, Grade::Easy, 2, date!(2026 - 12 - 04)),
            (4, Grade::Easy, 5, date!(2027 - 01 - 05)),
        ];
        for (level, grade, new_level, due) in cases {
            assert_eq!(
                schedule(level, grade, TODAY),
                (new_level, due),
                "{level} {grade:?}"
            );
        }
    }

    #[test]
    fn local_today_is_a_plausible_date() {
        assert!(local_today().year() >= 2026);
    }
}
