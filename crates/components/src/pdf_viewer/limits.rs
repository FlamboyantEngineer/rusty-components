//! What a page may ask the engine to hold: an image states its size before its data, and the
//! engine makes room for that size, which ends the application when there is none
//! (RC-PDF-VIEWER-1.9).

use std::collections::{BTreeMap, HashMap, HashSet};

use hayro::hayro_syntax::content::{TypedIter, ops::TypedInstruction};
use hayro::hayro_syntax::object::dict::keys;
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, Stream};
use hayro::hayro_syntax::page::{Page, Resources};

/// The most pixels one image may say it has: 16,384 by 16,384.
const MAX_IMAGE_PIXELS: u64 = 1 << 28;
/// The most colour values one image may say it has.
const MAX_IMAGE_SAMPLES: u64 = 1 << 30;
/// The most objects of a page looked through; a page with more is refused.
const MAX_OBJECTS: usize = 200_000;
/// The most times a page may draw its forms where it cannot be given up on: seconds of work.
const MAX_FORM_DRAWS: u64 = 1 << 18;
/// How deep the engine draws forms within forms.
const MAX_FORM_DEPTH: usize = 50;

/// Whether an image the page reaches (through its forms, patterns, fonts and annotations, or
/// written in its content) says it is larger than the engine should make room for.
pub(crate) fn asks_too_much<'a>(page: &Page<'a>) -> bool {
    if page.page_stream().is_some_and(has_large_inline_image) {
        return true;
    }
    let resources = page.resources();
    let mut waiting: Vec<(Object<'a>, bool)> = [
        &resources.x_objects,
        &resources.patterns,
        &resources.fonts,
        &resources.ext_g_states,
        &resources.shadings,
    ]
    .into_iter()
    .map(|dict| (Object::Dict(dict.clone()), false))
    .collect();
    if let Some(annotations) = page.raw().get::<Array<'_>>(keys::ANNOTS) {
        waiting.push((Object::Array(annotations), false));
    }
    let mut seen: HashSet<ObjectIdentifier> = HashSet::new();
    let mut looked = 0;
    // `draws` marks the glyphs of a font, whose streams do not say that they are content.
    while let Some((object, draws)) = waiting.pop() {
        looked += 1;
        if looked > MAX_OBJECTS {
            return true;
        }
        let mut wait = |entry: MaybeRef<Object<'a>>, draws: bool| match entry {
            MaybeRef::Ref(reference) => {
                let id = ObjectIdentifier::from(reference);
                if seen.insert(id)
                    && let Some(object) = page.xref().get::<Object<'_>>(id)
                {
                    waiting.push((object, draws));
                }
            }
            MaybeRef::NotRef(object @ (Object::Dict(_) | Object::Array(_) | Object::Stream(_))) => {
                waiting.push((object, draws));
            }
            MaybeRef::NotRef(_) => {}
        };
        let dict = match object {
            Object::Array(array) => {
                for entry in array.raw_iter() {
                    wait(entry, draws);
                }
                continue;
            }
            Object::Stream(stream) => {
                if is_large_image(stream.dict()) {
                    return true;
                }
                let draws = draws
                    || stream.dict().contains_key(keys::PATTERN_TYPE)
                    || (stream.dict().get::<Name<'_>>(keys::SUBTYPE))
                        .is_some_and(|kind| kind.as_str() == "Form");
                if draws && content_has_large_image(&stream) {
                    return true;
                }
                stream.dict().clone()
            }
            Object::Dict(dict) => dict,
            Object::Null(_)
            | Object::Boolean(_)
            | Object::Number(_)
            | Object::String(_)
            | Object::Name(_) => continue,
        };
        for (name, entry) in dict.entries() {
            // Where an annotation belongs and where it leads are other pages' matter.
            if !matches!(
                name.as_str(),
                "Parent" | "P" | "Popup" | "Dest" | "A" | "AA"
            ) {
                wait(entry, draws || name.as_ref() == keys::CHAR_PROCS);
            }
        }
    }
    false
}

/// Whether the page's content draws forms too many times, by forms that draw forms: seven of them,
/// each drawing the next ten times, are ten million drawings in 2 KB. Each form is read once,
/// whatever it draws.
pub(crate) fn draws_too_many_forms(page: &Page<'_>) -> bool {
    let Some(content) = page.page_stream() else {
        return false;
    };
    let mut drawn = 0_u64;
    let mut read = HashMap::new();
    let mut level = forms_in(content, page.resources());
    for _ in 0..MAX_FORM_DEPTH {
        if level.is_empty() {
            return false;
        }
        let mut next: FormDraws<'_> = BTreeMap::new();
        for (id, (times, form, resources)) in level {
            drawn = drawn.saturating_add(times);
            if drawn > MAX_FORM_DRAWS {
                return true;
            }
            let inside = read.entry(id).or_insert_with(|| {
                let own = form.dict().get::<Dict<'_>>(keys::RESOURCES);
                let resources = own.map_or(resources, Resources::new);
                form.decoded_data().map_or_else(
                    |_| BTreeMap::new(),
                    |content| forms_in(&content, &resources),
                )
            });
            for (id, (each, form, resources)) in &*inside {
                let entry = next
                    .entry(*id)
                    .or_insert_with(|| (0, form.clone(), resources.clone()));
                entry.0 = entry.0.saturating_add(times.saturating_mul(*each));
            }
        }
        level = next;
    }
    false
}

/// The forms a content stream draws: how many times, and the resources it draws them with, which
/// a form without its own uses.
type FormDraws<'a> = BTreeMap<ObjectIdentifier, (u64, Stream<'a>, Resources<'a>)>;

fn forms_in<'a>(content: &[u8], resources: &Resources<'a>) -> FormDraws<'a> {
    let mut forms = BTreeMap::new();
    let mut instructions = TypedIter::new(content);
    while let Some(instruction) = instructions.next() {
        if let TypedInstruction::XObject(drawn) = instruction
            && let Some(form) = resources.get_x_object(drawn.0)
            && (form.dict().get::<Name<'_>>(keys::SUBTYPE))
                .is_some_and(|kind| kind.as_str() == "Form")
        {
            let entry = forms
                .entry(form.obj_id())
                .or_insert_with(|| (0_u64, form, resources.clone()));
            entry.0 += 1;
        }
    }
    forms
}

/// Whether an image's dictionary, written out or abbreviated, says more than the limits.
fn is_large_image(dict: &Dict<'_>) -> bool {
    let side = |long: &[u8], short: &[u8]| {
        dict.get::<i64>(long)
            .or_else(|| dict.get::<i64>(short))
            .map_or(0, i64::unsigned_abs)
    };
    let pixels = side(keys::WIDTH, keys::W).saturating_mul(side(keys::HEIGHT, keys::H));
    // Inks, or the four of the largest other colour space.
    let inks = [keys::COLORSPACE, keys::CS]
        .into_iter()
        .find_map(|key| dict.get::<Array<'_>>(key))
        .and_then(|space| space.iter::<Object<'_>>().nth(1))
        .and_then(|names| match names {
            Object::Array(names) => Some(names.raw_iter().count() as u64),
            Object::Null(_)
            | Object::Boolean(_)
            | Object::Number(_)
            | Object::String(_)
            | Object::Name(_)
            | Object::Dict(_)
            | Object::Stream(_) => None,
        });
    pixels > MAX_IMAGE_PIXELS || pixels.saturating_mul(inks.unwrap_or(1).max(1)) > MAX_IMAGE_SAMPLES
}

fn content_has_large_image(stream: &Stream<'_>) -> bool {
    stream
        .decoded_data()
        .is_ok_and(|content| has_large_inline_image(&content))
}

/// Whether a content stream holds an image (`BI … ID … EI`) beyond the limits.
fn has_large_inline_image(content: &[u8]) -> bool {
    if !content.windows(2).any(|pair| pair == b"BI") {
        return false;
    }
    let mut instructions = TypedIter::new(content);
    while let Some(instruction) = instructions.next() {
        if let TypedInstruction::InlineImage(image) = instruction
            && is_large_image(image.0.dict())
        {
            return true;
        }
    }
    false
}
