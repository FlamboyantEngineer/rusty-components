//! What tells one tab from another across frames (RC-TABS-1.9): not its place, which changes as
//! tabs come and go before it.

/// A tab's salt: the label it had when it came, and which of the tabs that came with that label
/// it is. It outlives a change of label, and a run gives the same tabs the same salts again, so
/// egui's saved memory fits.
pub(crate) type Salt = (String, u32);

/// A salt for a tab that comes with `label`, unlike all of `taken`.
fn fresh<'s>(label: &str, taken: impl Iterator<Item = &'s Salt>) -> Salt {
    let mut used: Vec<u32> = taken
        .filter(|(text, _)| text == label)
        .map(|(_, nth)| *nth)
        .collect();
    used.sort_unstable();
    // The first number that is free.
    let nth = used
        .iter()
        .fold(0, |free, nth| if *nth == free { free + 1 } else { free });
    (label.to_owned(), nth)
}

/// The salts of the tabs `keys`, labelled `labels`, by last frame's keys and salts in `last`,
/// which it brings up to date.
pub(crate) fn by_key<T: PartialEq + Clone>(
    last: &mut Vec<(T, Salt)>,
    keys: &[(T, String)],
) -> Vec<Salt> {
    let mut now: Vec<(T, Salt)> = Vec::with_capacity(keys.len());
    for (key, label) in keys {
        let salt = last.iter().find(|(known, _)| known == key).map_or_else(
            || fresh(label, last.iter().chain(&now).map(|(_, salt)| salt)),
            |(_, salt)| salt.clone(),
        );
        now.push((key.clone(), salt));
    }
    *last = now;
    last.iter().map(|(_, salt)| salt.clone()).collect()
}

/// The salts of tabs whose keys cannot be kept, by last frame's labels and salts in `last`, which
/// it brings up to date. A tab is the one that had its label; when as many tabs have new labels as
/// labels went, those tabs were renamed, in order.
pub(crate) fn by_label(last: &mut Vec<(String, Salt)>, labels: &[&str]) -> Vec<Salt> {
    let mut left: Vec<Option<&(String, Salt)>> = last.iter().map(Some).collect();
    let mut found: Vec<Option<Salt>> = labels
        .iter()
        .map(|label| {
            left.iter_mut()
                .find(|known| known.is_some_and(|(text, _)| text == label))
                .and_then(Option::take)
                .map(|(_, salt)| salt.clone())
        })
        .collect();
    let gone: Vec<Salt> = left
        .iter()
        .flatten()
        .map(|(_, salt)| salt.clone())
        .collect();
    if gone.len() == found.iter().filter(|salt| salt.is_none()).count() {
        let mut gone = gone.into_iter();
        for salt in &mut found {
            *salt = salt.take().or_else(|| gone.next());
        }
    }
    let mut now: Vec<(String, Salt)> = Vec::with_capacity(labels.len());
    let known: Vec<Salt> = last.iter().map(|(_, salt)| salt.clone()).collect();
    for (label, salt) in labels.iter().zip(found) {
        let salt =
            salt.unwrap_or_else(|| fresh(label, known.iter().chain(now.iter().map(|(_, s)| s))));
        now.push(((*label).to_owned(), salt));
    }
    *last = now;
    last.iter().map(|(_, salt)| salt.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn salts(last: &mut Vec<(String, Salt)>, labels: &[&str]) -> Vec<String> {
        by_label(last, labels)
            .into_iter()
            .map(|(text, nth)| format!("{text}{nth}"))
            .collect()
    }

    // RC-TABS-1.9: a tab keeps its salt as others come and go, as tabs reorder and as one is
    // renamed; two tabs with one label have different ones.
    #[test]
    fn a_tab_keeps_its_salt() {
        let mut last = Vec::new();
        assert_eq!(salts(&mut last, &["A", "B", "B"]), ["A0", "B0", "B1"]);
        assert_eq!(
            salts(&mut last, &["new", "A", "B", "B"]),
            ["new0", "A0", "B0", "B1"]
        );
        assert_eq!(
            salts(&mut last, &["B", "A", "B*", "new"]),
            ["B0", "A0", "B1", "new0"]
        );
        assert_eq!(salts(&mut last, &["A", "new", "B"]), ["A0", "new0", "B0"]);
        assert_eq!(
            salts(&mut last, &["A", "A", "new", "B"]),
            ["A0", "A1", "new0", "B0"]
        );
    }

    #[test]
    fn a_key_keeps_its_salt_under_any_label() {
        let keys = |all: &[(i32, &str)]| -> Vec<(i32, String)> {
            all.iter()
                .map(|(key, label)| (*key, (*label).to_owned()))
                .collect()
        };
        let mut last = Vec::new();
        let first = by_key(&mut last, &keys(&[(1, "A"), (2, "A")]));
        let next = by_key(&mut last, &keys(&[(3, "A"), (2, "B"), (1, "C")]));
        assert_eq!([&next[1], &next[2]], [&first[1], &first[0]]);
        assert!(!first.contains(&next[0]));
    }
}
