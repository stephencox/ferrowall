//! `FieldTypes/ExpiresField.php`: an account's expiry date, kept as `m/d/Y`. A date given in
//! another form (`2026-12-31`, `+1 day`) is turned into that form as PHP's `DateTime` reads
//! it; one it can't read is kept as given, and then refused.
//!
//! PHP's `DateTime` reads far more forms than these; these are the ones the page and the
//! API documentation use: `m/d/Y`, `Y-m-d`, `now`, `today`, `tomorrow`, `yesterday` and
//! `+N`/`-N` days, weeks, months or years.

use jiff::civil::Date;
use jiff::ToSpan;

use super::super::text_field::TextField;
use super::super::{Context, FieldState, FieldType};
use crate::validation::Validator;
use crate::{Error, OptionData};

#[derive(Debug, Clone, Default)]
pub(super) struct ExpiresField(TextField);

fn number(text: &str) -> Option<i64> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// The date `text` names, today being `today`; `None` when `DateTime` would throw (or the
/// form is not one of those above).
pub(crate) fn parse(text: &str, today: Date) -> Option<Date> {
    let text = text.trim().to_ascii_lowercase();
    match text.as_str() {
        "now" | "today" | "midnight" => return Some(today),
        "tomorrow" => return today.tomorrow().ok(),
        "yesterday" => return today.yesterday().ok(),
        _ => {}
    }
    if let Some((month, rest)) = text.split_once('/') {
        let (day, year) = rest.split_once('/')?;
        return Date::new(
            i16::try_from(number(year)?).ok()?,
            i8::try_from(number(month)?).ok()?,
            i8::try_from(number(day)?).ok()?,
        )
        .ok();
    }
    let parts: Vec<&str> = text.split('-').collect();
    if let [year, month, day] = parts.as_slice() {
        if year.len() == 4 {
            return Date::new(
                i16::try_from(number(year)?).ok()?,
                i8::try_from(number(month)?).ok()?,
                i8::try_from(number(day)?).ok()?,
            )
            .ok();
        }
    }
    let (sign, rest) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => (1, text.as_str()),
    };
    let (count, unit) = rest.trim().split_once(' ')?;
    let count = sign * number(count.trim())?;
    let unit = unit.trim().trim_end_matches('s');
    match unit {
        "day" => today.checked_add(count.days()).ok(),
        "week" => today.checked_add((count * 7).days()).ok(),
        "month" => today.checked_add(count.months()).ok(),
        "year" => today.checked_add(count.years()).ok(),
        _ => None,
    }
}

fn today() -> Date {
    jiff::Zoned::now().date()
}

impl FieldType for ExpiresField {
    fn class(&self) -> &'static str {
        r"OPNsense\Auth\FieldTypes\ExpiresField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        self.0.configure_text(setter, data)
    }

    fn set_value(&self, state: &mut FieldState, value: &str) {
        if state.loaded && !crate::php::empty(value) {
            match parse(value, today()) {
                Some(date) => state.store(&date.strftime("%m/%d/%Y").to_string()),
                None => state.store(value),
            }
        } else {
            state.store(value);
        }
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        let mut validators = self.0.text_validators(
            state,
            ctx.catalog.gettext(self.default_message()),
            ctx.catalog,
        );
        if !state.value.is_empty() {
            let valid = parse(&state.value, today()).is_some();
            validators.push(Validator::Callback {
                messages: if valid {
                    Vec::new()
                } else {
                    vec![ctx
                        .catalog
                        .gettext("Invalid expiration date format; use MM/DD/YYYY instead.")
                        .to_string()]
                },
            });
        }
        validators
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_read_as_phps_datetime_reads_them() {
        let today = Date::new(2026, 11, 20).unwrap();
        let shown =
            |text: &str| parse(text, today).map(|date| date.strftime("%m/%d/%Y").to_string());
        assert_eq!(shown("12/31/2026").as_deref(), Some("12/31/2026"));
        assert_eq!(shown("2026-12-31").as_deref(), Some("12/31/2026"));
        assert_eq!(shown("+1 day").as_deref(), Some("11/21/2026"));
        assert_eq!(shown("+2 weeks").as_deref(), Some("12/04/2026"));
        assert_eq!(shown("tomorrow").as_deref(), Some("11/21/2026"));
        assert_eq!(shown("13/45/2026"), None);
        assert_eq!(shown("someday"), None);
    }
}
