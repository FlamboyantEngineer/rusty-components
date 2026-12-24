//! Time zone field: a select field whose options are the IANA time zones, each with its offset
//! from UTC at a reference instant (`specs/TIME-ZONE-FIELD.md`, after ui-components'
//! `TimeZoneField`).

use std::sync::Arc;

use egui::{Id, Ui};

use crate::common::sort::OrderOnce as _;
use crate::{
    PickerEntry, PickerOption, SelectField, SelectFieldResponse,
    field_value::{FieldOptions, field_option_setters},
    strings,
};

/// The regions whose zones the field lists by default, beside `UTC`: the zone database's
/// geographic names, which leaves out its older aliases (`US/Eastern`, `Etc/GMT+5`).
const REGIONS: [&str; 10] = [
    "Africa",
    "America",
    "Antarctica",
    "Arctic",
    "Asia",
    "Atlantic",
    "Australia",
    "Europe",
    "Indian",
    "Pacific",
];

/// Older names of the geographic zones, each with the name the zone database keeps: the links of
/// its `backward` file, without those that are a country's own zone (`Europe/Vatican`).
const OLDER_NAMES: [(&str, &str); 71] = [
    ("Africa/Asmera", "Africa/Asmara"),
    ("Africa/Timbuktu", "Africa/Bamako"),
    (
        "America/Argentina/ComodRivadavia",
        "America/Argentina/Catamarca",
    ),
    ("America/Atka", "America/Adak"),
    ("America/Buenos_Aires", "America/Argentina/Buenos_Aires"),
    ("America/Catamarca", "America/Argentina/Catamarca"),
    ("America/Coral_Harbour", "America/Atikokan"),
    ("America/Cordoba", "America/Argentina/Cordoba"),
    ("America/Ensenada", "America/Tijuana"),
    ("America/Fort_Wayne", "America/Indiana/Indianapolis"),
    ("America/Godthab", "America/Nuuk"),
    ("America/Indianapolis", "America/Indiana/Indianapolis"),
    ("America/Jujuy", "America/Argentina/Jujuy"),
    ("America/Knox_IN", "America/Indiana/Knox"),
    ("America/Louisville", "America/Kentucky/Louisville"),
    ("America/Mendoza", "America/Argentina/Mendoza"),
    ("America/Montreal", "America/Toronto"),
    ("America/Nipigon", "America/Toronto"),
    ("America/Pangnirtung", "America/Iqaluit"),
    ("America/Porto_Acre", "America/Rio_Branco"),
    ("America/Rainy_River", "America/Winnipeg"),
    ("America/Rosario", "America/Argentina/Cordoba"),
    ("America/Santa_Isabel", "America/Tijuana"),
    ("America/Shiprock", "America/Denver"),
    ("America/Thunder_Bay", "America/Toronto"),
    ("America/Virgin", "America/St_Thomas"),
    ("America/Yellowknife", "America/Edmonton"),
    ("Antarctica/South_Pole", "Antarctica/McMurdo"),
    ("Asia/Ashkhabad", "Asia/Ashgabat"),
    ("Asia/Calcutta", "Asia/Kolkata"),
    ("Asia/Choibalsan", "Asia/Ulaanbaatar"),
    ("Asia/Chongqing", "Asia/Shanghai"),
    ("Asia/Chungking", "Asia/Shanghai"),
    ("Asia/Dacca", "Asia/Dhaka"),
    ("Asia/Harbin", "Asia/Shanghai"),
    ("Asia/Istanbul", "Europe/Istanbul"),
    ("Asia/Kashgar", "Asia/Urumqi"),
    ("Asia/Katmandu", "Asia/Kathmandu"),
    ("Asia/Macao", "Asia/Macau"),
    ("Asia/Rangoon", "Asia/Yangon"),
    ("Asia/Saigon", "Asia/Ho_Chi_Minh"),
    ("Asia/Tel_Aviv", "Asia/Jerusalem"),
    ("Asia/Thimbu", "Asia/Thimphu"),
    ("Asia/Ujung_Pandang", "Asia/Makassar"),
    ("Asia/Ulan_Bator", "Asia/Ulaanbaatar"),
    ("Atlantic/Faeroe", "Atlantic/Faroe"),
    ("Atlantic/Jan_Mayen", "Europe/Oslo"),
    ("Australia/ACT", "Australia/Sydney"),
    ("Australia/Canberra", "Australia/Sydney"),
    ("Australia/Currie", "Australia/Hobart"),
    ("Australia/LHI", "Australia/Lord_Howe"),
    ("Australia/NSW", "Australia/Sydney"),
    ("Australia/North", "Australia/Darwin"),
    ("Australia/Queensland", "Australia/Brisbane"),
    ("Australia/South", "Australia/Adelaide"),
    ("Australia/Tasmania", "Australia/Hobart"),
    ("Australia/Victoria", "Australia/Melbourne"),
    ("Australia/West", "Australia/Perth"),
    ("Australia/Yancowinna", "Australia/Broken_Hill"),
    ("Europe/Belfast", "Europe/London"),
    ("Europe/Kiev", "Europe/Kyiv"),
    ("Europe/Nicosia", "Asia/Nicosia"),
    ("Europe/Tiraspol", "Europe/Chisinau"),
    ("Europe/Uzhgorod", "Europe/Kyiv"),
    ("Europe/Zaporozhye", "Europe/Kyiv"),
    ("Pacific/Enderbury", "Pacific/Kanton"),
    ("Pacific/Johnston", "Pacific/Honolulu"),
    ("Pacific/Ponape", "Pacific/Pohnpei"),
    ("Pacific/Samoa", "Pacific/Pago_Pago"),
    ("Pacific/Truk", "Pacific/Chuuk"),
    ("Pacific/Yap", "Pacific/Chuuk"),
];

/// Every zone the field lists by default: `UTC` and the database's geographic zones, each once,
/// without the older names of the same zone (`Asia/Calcutta` for `Asia/Kolkata`).
pub fn time_zone_names() -> Vec<String> {
    let mut names: Vec<String> = jiff::tz::db()
        .available()
        .map(|name| name.as_str().to_owned())
        .filter(|name| {
            name.split_once('/')
                .is_some_and(|(region, _)| REGIONS.contains(&region))
        })
        .collect();
    names.push("UTC".to_owned());
    names.order_by(Ord::cmp);
    // An older name stays where the system's database lacks the newer one.
    let older: Vec<&str> = OLDER_NAMES
        .iter()
        .filter(|(_, kept)| {
            names
                .binary_search_by(|name| name.as_str().cmp(kept))
                .is_ok()
        })
        .map(|(older, _)| *older)
        .collect();
    names.retain(|name| !older.contains(&name.as_str()));
    names
}

/// The offset from UTC of `zone` at `instant` (seconds since 1970, UTC), in seconds; `None` for
/// a zone the database does not know.
pub fn time_zone_offset(zone: &str, instant: f64) -> Option<i32> {
    let zone = jiff::tz::TimeZone::get(zone).ok()?;
    let instant = jiff::Timestamp::from_second(instant.floor() as i64).ok()?;
    Some(zone.to_offset(instant).seconds())
}

/// `GMT`, `GMT+05:45` or `GMT-03:00`, as `Intl`'s `longOffset` writes an offset.
fn offset_text(seconds: i32) -> String {
    if seconds == 0 {
        return "GMT".to_owned();
    }
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.unsigned_abs() / 60;
    format!("GMT{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The options for `zones` at `instant` (to the quarter hour), west to east, then by
/// identifier; zones the database does not know are left out.
fn zone_options(zones: &[String], instant: Option<f64>) -> Vec<PickerOption> {
    let mut described: Vec<(Option<i32>, &String)> = zones
        .iter()
        .filter(|zone| jiff::tz::TimeZone::get(zone).is_ok())
        .map(|zone| (instant.and_then(|at| time_zone_offset(zone, at)), zone))
        .collect();
    described.order_by(Ord::cmp);
    described.dedup_by(|a, b| a.1 == b.1);
    described
        .into_iter()
        .map(|(offset, zone)| {
            let option = PickerOption::new(zone.clone(), zone.replace('_', " "));
            match offset {
                Some(offset) => option.description(offset_text(offset)),
                None => option,
            }
        })
        .collect()
}

/// A select field choosing an IANA time zone, such as `Europe/Paris` (RC-TIME-ZONE-FIELD-1).
#[must_use = "show it with `.show(ui)`"]
pub struct TimeZoneField<'a> {
    options: FieldOptions,
    value: &'a mut Option<String>,
    zones: Option<Vec<String>>,
    reference: Option<f64>,
    placeholder: Option<String>,
    clearable: bool,
    error: Option<String>,
}

impl<'a> TimeZoneField<'a> {
    /// A field named `label` choosing a zone identifier into `value`.
    pub fn new(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            zones: None,
            reference: None,
            placeholder: None,
            clearable: false,
            error: None,
        }
    }

    field_option_setters!(no_restore);

    /// The zones offered; every geographic zone of the database and `UTC` by default.
    pub fn zones(mut self, zones: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.zones = Some(zones.into_iter().map(Into::into).collect());
        self
    }

    /// The instant the offsets are read at, in seconds since 1970 (UTC), read to the quarter
    /// hour; without one the options show their identifiers alone.
    pub fn reference_time(mut self, instant: f64) -> Self {
        self.reference = Some(instant);
        self
    }

    /// The trigger's text without a value.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Adds a button that clears the zone.
    pub fn clearable(mut self, clearable: bool) -> Self {
        self.clearable = clearable;
        self
    }

    /// Adds a caller's error message.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> SelectFieldResponse {
        // The options are described once per zone list and quarter hour, and kept while they
        // are shown: a small shared cache replaces its oldest list, so it never grows.
        let quarter = self.reference.map(|at| (at / 900.0).floor() * 900.0);
        let shared = self.zones.is_none().then(|| {
            let id = Id::unique("rusty-components/time-zone-names");
            ui.data_mut(|data| {
                data.get_temp_mut_or_insert_with(id, || Arc::new(time_zone_names()))
                    .clone()
            })
        });
        let names: &[String] = match (&shared, &self.zones) {
            (Some(shared), _) => shared,
            (None, Some(zones)) => zones,
            (None, None) => &[],
        };
        // A chosen zone outside the list that the database reads, such as an alias, is offered
        // too (RC-TIME-ZONE-FIELD-1.3).
        let known = self
            .value
            .as_deref()
            .is_some_and(|zone| jiff::tz::TimeZone::get(zone).is_ok());
        let extra = self
            .value
            .as_deref()
            .filter(|zone| known && !names.iter().any(|listed| listed == zone));
        let key = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            match &shared {
                // The default list is one shared allocation: its address names it.
                Some(shared) => (Arc::as_ptr(shared) as usize, shared.len()).hash(&mut hasher),
                None => names.hash(&mut hasher),
            }
            extra.hash(&mut hasher);
            quarter.map(f64::to_bits).hash(&mut hasher);
            hasher.finish()
        };
        let options = cached_options(ui, key, || {
            let mut zones = names.to_vec();
            zones.extend(extra.map(str::to_owned));
            zone_options(&zones, quarter)
                .into_iter()
                .map(PickerEntry::from)
                .collect()
        });
        let unknown = self.value.is_some() && !known;
        let error = self
            .error
            .clone()
            .or_else(|| unknown.then(|| strings::TIME_ZONE_UNKNOWN.to_owned()));
        let mut field = SelectField::single(String::new(), self.value)
            .with_options(self.options)
            .options_ref(&options)
            .filterable(true)
            .also_named(&OLDER_NAMES)
            .clearable(self.clearable)
            .error(error.as_deref());
        if let Some(placeholder) = self.placeholder {
            field = field.placeholder(placeholder);
        }
        field.show(ui)
    }
}

/// How many described zone lists the shared cache keeps.
const KEPT_LISTS: usize = 4;

/// The described options under `key`, made by `describe` when the shared cache lacks them. The
/// cache keeps the [`KEPT_LISTS`] lists used last.
fn cached_options(
    ui: &Ui,
    key: u64,
    describe: impl FnOnce() -> Vec<PickerEntry>,
) -> Arc<Vec<PickerEntry>> {
    type Kept = Vec<(u64, Arc<Vec<PickerEntry>>)>;
    let id = Id::unique("rusty-components/time-zone-options");
    let found = ui.data_mut(|data| {
        let kept = data.get_temp_mut_or_default::<Kept>(id);
        let at = kept.iter().position(|(kept_key, _)| *kept_key == key)?;
        let entry = kept.remove(at);
        let options = Arc::clone(&entry.1);
        kept.push(entry);
        Some(options)
    });
    if let Some(options) = found {
        return options;
    }
    let options = Arc::new(describe());
    ui.data_mut(|data| {
        let kept = data.get_temp_mut_or_default::<Kept>(id);
        if kept.len() >= KEPT_LISTS {
            kept.remove(0);
        }
        kept.push((key, Arc::clone(&options)));
    });
    options
}

#[cfg(test)]
mod tests {
    use super::{offset_text, time_zone_names, time_zone_offset, zone_options};

    #[test]
    fn offsets_and_order() {
        assert_eq!(offset_text(0), "GMT");
        assert_eq!(offset_text(20_700), "GMT+05:45");
        assert_eq!(offset_text(-10_800), "GMT-03:00");
        let names = time_zone_names();
        assert!(names.iter().any(|name| name == "Europe/Paris"));
        assert!(names.iter().any(|name| name == "UTC"));
        assert!(!names.iter().any(|name| name.starts_with("US/")));
        // 1 July 2026, noon UTC: Paris keeps summer time.
        let july = 1_782_907_200.0;
        assert_eq!(time_zone_offset("Europe/Paris", july), Some(7200));
        assert_eq!(time_zone_offset("Nowhere/Else", july), None);
        let zones = ["Asia/Kathmandu", "America/New_York", "UTC", "Nowhere/Else"]
            .map(str::to_owned)
            .to_vec();
        let options = zone_options(&zones, Some(july));
        let shown: Vec<(&str, Option<&str>)> = options
            .iter()
            .map(|option| (option.label.as_str(), option.description.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                ("America/New York", Some("GMT-04:00")),
                ("UTC", Some("GMT")),
                ("Asia/Kathmandu", Some("GMT+05:45")),
            ]
        );
    }
}
