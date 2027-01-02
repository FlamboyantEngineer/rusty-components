//! Comment thread: one discussion, its anchor, an opening comment and its replies, resolve and
//! reopen, and a composer for the next reply (`specs/COMMENT-THREAD.md`, after ui-components'
//! `CommentThread` and `CommentThreadReply`).

use std::collections::{HashMap, HashSet};

use egui::{
    Align, Frame, IdSalt, Layout, Margin, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder,
    accesskit, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::memory;
use crate::common::part::slice_part;
use crate::common::{access::accesskit_node, setters};
use crate::relative_time::Clock;
use crate::{
    Avatar, Badge, Button, CommentComposer, CommentComposerImagesResponse, CommentFormat,
    CommentImageData, CommentMention, CommentText, ConfirmDialog, ConfirmOutcome, DropdownMenu,
    ExpandToggle, Glyph, ImageResolver, ImageUpload, InlineError, MentionSource, MenuEntry,
    MenuItem, RelativeTime, Spinner, Submission, Tone, Variant, menu_entries::show_entries,
    strings,
};

/// The bar that marks the selected thread, at the start of its padding: its thickness and how far
/// in it starts.
const MARK: f32 = 3.0;
const MARK_INSET: f32 = 3.0;
/// `.ui-comment-thread { padding: 10px }`: the bar ends as far from the card's corners.
const PADDING: f32 = 10.0;

/// Who wrote a comment: a name, and optionally the initials and color key of their avatar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentAuthor {
    /// The display name.
    pub name: String,
    /// The avatar's initials; taken from the name by default.
    pub initials: Option<String>,
    /// Picks the avatar's color slot; the name by default.
    pub color_key: Option<String>,
}

impl CommentAuthor {
    /// An author named `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            initials: None,
            color_key: None,
        }
    }

    setters! {
        /// The avatar's initials.
        #[must_use]
        initials(initials: impl Into<String>) = Some(initials.into());
        /// Picks the avatar's color slot.
        #[must_use]
        color_key(key: impl Into<String>) = Some(key.into());
    }

    fn avatar(&self, size: Size) -> Avatar {
        Avatar::of(&self.name, self.initials.as_ref(), self.color_key.as_ref())
            .size(size)
            .decorative(true)
    }
}

/// One comment of a thread (`CommentThreadReply`, RC-COMMENT-THREAD-2).
#[derive(Clone, Debug, PartialEq)]
pub struct ThreadComment {
    /// Identifies the comment; edits, deletions and actions report it.
    pub id: String,
    /// Who wrote it.
    pub author: CommentAuthor,
    /// When it was written, as `RelativeTime` reads it; none leaves the time out.
    pub time: Option<String>,
    /// Marks it edited.
    pub edited: bool,
    /// The stored text, mentions as tokens.
    pub text: String,
    /// How the text reads.
    pub format: CommentFormat,
    /// Offers Edit, which opens an editor in place (`onEdit`).
    pub editable: bool,
    /// Offers Delete (`onDelete`).
    pub deletable: bool,
    /// Whether Delete asks first; the thread's setting by default, which is yes.
    pub confirms_delete: Option<bool>,
    /// The host's own menu entries, after Edit and Delete (`menuItems`).
    pub menu: Vec<MenuEntry>,
    /// Where the last edit's save stands, as the host reports it after
    /// [`CommentThreadResponse::edited`].
    pub save: Submission,
    /// Where the last deletion stands, as the host reports it after
    /// [`CommentThreadResponse::deleted`].
    pub delete: Submission,
    /// What a failed save or deletion says; "The action could not be completed." by default.
    pub error: Option<String>,
    /// The host's tokens over the text as written, drawn as [`crate::CommentText::tokens`]
    /// draws them (RC-COMMENT-THREAD-3.9).
    pub tokens: Vec<crate::MessageToken>,
}

impl ThreadComment {
    /// Why its last edit or deletion failed.
    fn failure(&self) -> String {
        self.error
            .clone()
            .unwrap_or_else(|| strings::ACTION_FAILED.to_owned())
    }

    /// A comment `id` by `author` reading `text`.
    pub fn new(id: impl Into<String>, author: CommentAuthor, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            author,
            time: None,
            edited: false,
            text: text.into(),
            format: CommentFormat::Plain,
            editable: false,
            deletable: false,
            confirms_delete: None,
            menu: Vec::new(),
            save: Submission::Idle,
            delete: Submission::Idle,
            error: None,
            tokens: Vec::new(),
        }
    }

    setters! {
        /// The host's tokens over the text as written (RC-COMMENT-THREAD-3.9).
        #[must_use]
        tokens(tokens: Vec<crate::MessageToken>) = tokens;
        /// When it was written.
        #[must_use]
        time(time: impl Into<String>) = Some(time.into());
        /// Marks it edited.
        #[must_use]
        edited(edited: bool) = edited;
        /// How the text reads.
        #[must_use]
        format(format: CommentFormat) = format;
    }

    /// Offers Edit and Delete.
    #[must_use]
    pub fn editable(mut self, editable: bool, deletable: bool) -> Self {
        self.editable = editable;
        self.deletable = deletable;
        self
    }

    setters! {
        /// Whether Delete asks first.
        #[must_use]
        confirms_delete(confirms: bool) = Some(confirms);
        /// The host's own menu entries.
        #[must_use]
        menu(entries: Vec<MenuEntry>) = entries;
    }

    fn has_menu(&self) -> bool {
        self.editable || self.deletable || !self.menu.is_empty()
    }
}

/// What an activity row says is going on (RC-COMMENT-THREAD-1.12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivityKind {
    /// A reply being posted.
    #[default]
    Pending,
    /// Someone writing.
    Typing,
    /// A reply that failed.
    Error,
}

/// A row after the comments: a reply being posted, someone typing, a reply that failed
/// (RC-COMMENT-THREAD-1.12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadActivity {
    /// Identifies the row; Cancel and Retry report it.
    pub key: String,
    /// What it shows.
    pub kind: ActivityKind,
    /// What it says.
    pub label: String,
    /// Offers Cancel.
    pub cancellable: bool,
    /// Offers Retry.
    pub retryable: bool,
}

impl ThreadActivity {
    /// A row `key` of `kind` reading `label`.
    pub fn new(key: impl Into<String>, kind: ActivityKind, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            kind,
            label: label.into(),
            cancellable: false,
            retryable: false,
        }
    }

    /// Offers Cancel and Retry.
    #[must_use]
    pub fn actions(mut self, cancel: bool, retry: bool) -> Self {
        self.cancellable = cancel;
        self.retryable = retry;
        self
    }
}

/// The thread's reply box: a comment composer's options (`reply`, RC-COMMENT-THREAD-1.2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplyOptions {
    /// Names the text box; "Reply", or "Add a comment" for a new thread.
    pub label: Option<String>,
    /// A hint while the draft is empty; the label by default.
    pub placeholder: Option<String>,
    /// The submit button's label; "Reply", or "Comment" for a new thread.
    pub submit_label: Option<String>,
    /// The rows the text box shows at least.
    pub min_rows: Option<usize>,
    /// Shows the buttons only while focus is in the composer.
    pub actions_on_focus: bool,
    /// Keeps the draft in egui's persisted memory.
    pub persist: bool,
    /// Where the last reply stands, as the host reports it after
    /// [`CommentThreadResponse::replied`].
    pub submission: Submission,
    /// Shows the composer only while the thread is selected (`visibility: 'selected'`).
    pub only_when_selected: bool,
}

/// An entry of a comment's or the thread's menu that the reader chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadAction {
    /// The comment whose menu it was; none for the thread's own entries.
    pub comment: Option<String>,
    /// The entry's id.
    pub id: String,
}

/// What [`CommentThread::show`] reports.
#[derive(Debug)]
pub struct CommentThreadResponse {
    /// The thread's group.
    pub response: Response,
    /// A reply posted this frame (`reply.onSubmit`).
    pub replied: Option<String>,
    /// The resolved state the reader asked for (`onResolvedChange`).
    pub resolve: Option<bool>,
    /// A comment's edited text to save, by comment id (`onEdit`).
    pub edited: Option<(String, String)>,
    /// A comment to delete, by id (`onDelete`).
    pub deleted: Option<String>,
    /// A menu entry the reader chose (`onAction`).
    pub action: Option<ThreadAction>,
    /// The close button was pressed (`onClose`).
    pub closed: bool,
    /// The expanded state the reader asked for (`onExpandedChange`).
    pub expanded: Option<bool>,
    /// The activity row whose Cancel was pressed, by key.
    pub cancel_activity: Option<String>,
    /// The activity row whose Retry was pressed, by key.
    pub retry_activity: Option<String>,
    /// The composer whose add-image button was pressed: the host opens its chooser and puts the
    /// images in with [`CommentThread::insert_images`] (RC-COMMENT-THREAD-3.6).
    pub add_image: Option<ThreadComposerKey>,
    /// What the reader did with images in the thread's composers: dropped files, retries and
    /// uploads to stop.
    pub images: CommentComposerImagesResponse,
    /// The destination of a link followed in a comment's text in this pass: a Markdown link or a
    /// link of a reference chip (RC-COMMENT-THREAD-3.9).
    pub clicked_link: Option<String>,
}

/// One of a thread's composers: the reply box, or the editor of a comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadComposerKey {
    /// The reply box (or the new thread's first comment).
    Reply,
    /// The editor of the comment with this id.
    Comment(String),
}

/// A comment's open editor.
#[derive(Clone, Debug, Default)]
struct Editor {
    draft: String,
    awaiting: Option<String>,
    failed: bool,
    started: bool,
}

/// What a thread keeps between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    expanded: Option<bool>,
    show_all: bool,
    editors: HashMap<String, Editor>,
    /// The comment whose delete confirmation is open.
    confirm: Option<String>,
    /// A deletion asked for and not seen through, by comment id.
    deleting: Option<String>,
    /// Comments whose immediate deletion failed.
    delete_failed: HashSet<String>,
    /// The revealed reply that takes focus.
    focus_reply: Option<String>,
    /// The menu button of the comment whose editor holds the focus: it takes that once the editor
    /// closes.
    editor_menu: Option<egui::Id>,
    /// The comment whose editor opens in the next pass, past the click or key that chose Edit.
    opening: Option<String>,
    /// The highlighted comment last frame, to scroll once a change.
    highlighted: Option<String>,
    /// The width of the header's trailing controls last frame.
    trailing_width: Option<f32>,
}

/// Draws extra controls in a thread's header.
type HeaderActions<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;
/// Draws a comment's content in place of its text; true when it did.
type CommentBody<'a> = Box<dyn FnMut(&mut Ui, &ThreadComment) -> bool + 'a>;
/// Draws after a comment's content.
type CommentReactions<'a> = Box<dyn FnMut(&mut Ui, &ThreadComment) + 'a>;
/// Draws the host's own composer.
type ThreadComposer<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;
/// Draws a mention's card, as [`CommentText::mention_card`] takes it.
type ThreadMentionCard<'a> = Box<dyn FnMut(Option<&mut Ui>, &CommentMention) -> bool + 'a>;

/// A comment thread: an anchor, comments, resolve and reopen, activity, an error and a reply box,
/// as ui-components' `CommentThread` (RC-COMMENT-THREAD-1). The host owns the comments and their
/// saving; the response reports what the reader did.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{CommentAuthor, CommentThread, ReplyOptions, ThreadComment};
/// let comments = [ThreadComment::new("1", CommentAuthor::new("Ana Lopez"), "Is this final?")];
/// let thread = CommentThread::new("thread", &comments)
///     .quote("the second paragraph")
///     .reply(ReplyOptions::default())
///     .show(ui);
/// if let Some(text) = thread.replied {
///     println!("reply {text}");
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct CommentThread<'a> {
    id_salt: IdSalt,
    comments: &'a [ThreadComment],
    label: Option<String>,
    quote: Option<String>,
    resolved: bool,
    keeps_composer: bool,
    resolvable: bool,
    resolve_pending: bool,
    resolve_icon_only: bool,
    status_icon_only: bool,
    resolve_in_menu: bool,
    read_only: bool,
    selected: bool,
    error: Option<String>,
    visible_replies: Option<usize>,
    indent_replies: bool,
    activity: &'a [ThreadActivity],
    highlighted: Option<&'a str>,
    closable: bool,
    menu: Vec<MenuEntry>,
    first_in_menu: bool,
    author: Option<(CommentAuthor, Option<String>)>,
    reply: Option<ReplyOptions>,
    collapsible: bool,
    expanded: Option<&'a mut bool>,
    default_expanded: bool,
    confirms_delete: bool,
    mentions: Option<MentionSource<'a>>,
    now: f64,
    clock: Clock,
    link_schemes: &'a [&'a str],
    web_links: bool,
    markup_images: crate::MarkupImagePolicy,
    width: Option<f32>,
    header_actions: Option<HeaderActions<'a>>,
    body: Option<CommentBody<'a>>,
    reactions: Option<CommentReactions<'a>>,
    mention_card: Option<ThreadMentionCard<'a>>,
    composer: Option<ThreadComposer<'a>>,
    images: Option<ImageResolver<'a>>,
    references: Option<crate::MessageReferenceResolver<'a>>,
    uploads: &'a [ImageUpload],
    insert: Option<(ThreadComposerKey, Vec<CommentImageData>)>,
    math: bool,
    #[cfg(feature = "math")]
    math_renderer: Option<crate::MathRenderer<'a>>,
}

impl<'a> CommentThread<'a> {
    /// A thread keyed by `id_salt` of `comments`, the opening comment first; none makes a new
    /// thread whose composer starts the discussion.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        comments: &'a [ThreadComment],
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            comments,
            label: None,
            quote: None,
            resolved: false,
            keeps_composer: false,
            resolvable: false,
            resolve_pending: false,
            resolve_icon_only: false,
            status_icon_only: false,
            resolve_in_menu: false,
            read_only: false,
            selected: false,
            error: None,
            visible_replies: None,
            indent_replies: false,
            activity: &[],
            highlighted: None,
            closable: false,
            menu: Vec::new(),
            first_in_menu: false,
            author: None,
            reply: None,
            collapsible: false,
            expanded: None,
            default_expanded: true,
            confirms_delete: true,
            mentions: None,
            now: 0.0,
            clock: Clock::Fixed(0),
            link_schemes: &[],
            web_links: false,
            markup_images: crate::MarkupImagePolicy::Show,
            width: None,
            header_actions: None,
            body: None,
            reactions: None,
            mention_card: None,
            composer: None,
            images: None,
            references: None,
            uploads: &[],
            insert: None,
            math: true,
            #[cfg(feature = "math")]
            math_renderer: None,
        }
    }

    setters! {
        /// Shows the images comments name and lets the reply box and each comment's editor take
        /// images (`images`, RC-COMMENT-THREAD-3.6): `resolve` gives the address a source loads
        /// from, as [`CommentText::images`] and [`CommentComposer::images`] take it.
        images(resolve: ImageResolver<'a>) = Some(resolve);
        /// Draws the reference tokens among each comment's [`ThreadComment::tokens`] as record chips
        /// with what `resolve` returns, as [`crate::CommentText::references`] does
        /// (RC-COMMENT-THREAD-3.9).
        references(resolve: crate::MessageReferenceResolver<'a>) = Some(resolve);
        /// Where the uploads of the composers' pending images stand ([`CommentComposer::uploads`]).
        uploads(uploads: &'a [ImageUpload]) = uploads;
    }

    /// Puts `images` into the draft of composer `key` this frame
    /// ([`CommentComposer::insert_images`]).
    pub fn insert_images(mut self, key: ThreadComposerKey, images: Vec<CommentImageData>) -> Self {
        self.insert = Some((key, images));
        self
    }

    setters! {
        /// Names the group; "Comment thread" by default.
        label(label: impl Into<String>) = Some(label.into());
        /// The text the thread is about, quoted in the header.
        quote(quote: impl Into<String>) = Some(quote.into());
        /// Whether the thread is resolved: a Resolved badge, and no composer but one that holds a
        /// text already (RC-COMMENT-THREAD-1.4).
        resolved(resolved: bool) = resolved;
        /// Draws the composer of a resolved thread too, as while the host's own
        /// ([`Self::composer`]) holds a text; the reply box tells that by itself.
        keeps_composer(keeps: bool) = keeps;
        /// Offers Resolve or Reopen; a press reports [`CommentThreadResponse::resolve`].
        resolvable(resolvable: bool) = resolvable;
        /// Holds Resolve or Reopen pending while the host changes the state.
        resolve_pending(pending: bool) = pending;
        /// Shows Resolve and Reopen as their glyph alone, named and with a tooltip.
        resolve_icon_only(icon_only: bool) = icon_only;
        /// Shows the Resolved chip as its glyph alone, named and with a tooltip
        /// (RC-COMMENT-THREAD-1.11).
        status_icon_only(icon_only: bool) = icon_only;
        /// Offers Reopen as an entry of the header menu (RC-COMMENT-THREAD-1.16).
        resolve_in_menu(in_menu: bool) = in_menu;
        /// No composer, no resolve button and no comment menus (RC-COMMENT-THREAD-1.6).
        read_only(read_only: bool) = read_only;
        /// The thread whose anchor is current: raised, with the shared shadow.
        selected(selected: bool) = selected;
        /// An error after the comments (RC-COMMENT-THREAD-1.7).
        error(error: Option<impl Into<String>>) = error.map(Into::into);
        /// Shows the opening comment and the latest `count` replies, with a button for the rest
        /// (RC-COMMENT-THREAD-1.5).
        visible_replies(count: usize) = Some(count);
        /// Indents every reply under the opening comment (RC-COMMENT-THREAD-1.10).
        indent_replies(indent: bool) = indent;
        /// Rows after the comments (RC-COMMENT-THREAD-1.12).
        activity(activity: &'a [ThreadActivity]) = activity;
        /// The comment to point the reader at: tinted, revealed and scrolled to
        /// (RC-COMMENT-THREAD-1.13).
        highlighted(id: Option<&'a str>) = id;
        /// Adds a close button at the header's end (RC-COMMENT-THREAD-1.14).
        closable(closable: bool) = closable;
        /// The thread's own menu entries, in a header menu (RC-COMMENT-THREAD-1.15).
        menu(entries: Vec<MenuEntry>) = entries;
        /// Moves the opening comment's menu into the header menu (RC-COMMENT-THREAD-1.15).
        first_in_menu(first: bool) = first;
    }

    /// Who started a thread with no comments yet, and when (RC-COMMENT-THREAD-1.17).
    pub fn author(mut self, author: CommentAuthor, time: Option<String>) -> Self {
        self.author = Some((author, time));
        self
    }

    setters! {
        /// Draws a composer for the next reply (RC-COMMENT-THREAD-1.2).
        reply(options: ReplyOptions) = Some(options);
        /// Draws the host's own composer in place of the reply box, such as a message composer with
        /// an emoji button, under the same line and while a reply box would show (`composer`,
        /// RC-COMMENT-THREAD-1.21); the host posts what it sends.
        composer(composer: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(composer));
        /// Adds an expand toggle that folds the body away (RC-COMMENT-THREAD-1.19).
        collapsible(collapsible: bool) = collapsible;
        /// The expanded state, controlled.
        expanded(expanded: &'a mut bool) = Some(expanded);
        /// Whether an uncontrolled collapsible thread starts expanded; yes by default.
        default_expanded(expanded: bool) = expanded;
        /// Whether Delete asks first, for comments that do not say; yes by default.
        confirms_delete(confirms: bool) = confirms;
        /// Lets `@` mention people in the reply box and the comment editors (RC-COMMENT-THREAD-3.1).
        mentions(search: MentionSource<'a>) = Some(search);
        /// Whether Markdown comments typeset `$…$` and `$$…$$` as math (RC-COMMENT-THREAD-3.7): on
        /// by default.
        math(math: bool) = math;
        /// Typesets comment math with `renderer` instead of [`crate::render_latex_math`].
        #[cfg(feature = "math")]
        math_renderer(renderer: crate::MathRenderer<'a>) = Some(renderer);
        /// The card each mention chip in the comments opens (`renderCard`, RC-COMMENT-THREAD-3.4):
        /// given no `Ui` it answers whether a mention has a card, given one it draws it.
        mention_card(card: impl FnMut(Option<&mut Ui>, &CommentMention) -> bool + 'a)
            = Some(Box::new(card));
        /// Now, in seconds since 1970 UTC, which the comments' times read against.
        now(now: f64) = now;
        /// The reader's clock offset east of UTC, in minutes, which the comments' days and absolute
        /// times read on; UTC by default (RC-COMMENT-THREAD-1.22). It is one offset for every time:
        /// [`Self::time_zone`] reads each in its own half of the year.
        utc_offset_minutes(minutes: i32) => clock = Clock::Fixed(i64::from(minutes) * 60);
        /// The reader's time zone in place of a fixed offset, such as
        /// `jiff::tz::TimeZone::system()`: each time reads with the offset the zone had then
        /// (RC-COMMENT-THREAD-1.22).
        time_zone(time_zone: jiff::tz::TimeZone) => clock = Clock::Zone(time_zone);
        /// Links the host's own `schemes` too in Markdown comments, such as `["item"]` for
        /// `[Item 12](item:12)` (RC-COMMENT-THREAD-3.10): a followed one is only reported in
        /// `clicked_link` and never opened. `javascript`, `vbscript`, `data` and `file` stay
        /// refused.
        link_schemes(schemes: &'a [&'a str]) = schemes;
        /// Makes web addresses written as plain text in Markdown comments links
        /// (RC-COMMENT-THREAD-3.10); off by default.
        web_links(web_links: bool) = web_links;
        /// What Markdown images in Markdown comments draw
        /// (RC-COMMENT-THREAD-3.8): the picture, fetched from its address once it comes near the view (the
        /// default), or, for writers the reader does not trust, a link, which fetches nothing until
        /// the reader follows it ([`crate::MarkupImagePolicy::Link`]).
        markup_images(images: crate::MarkupImagePolicy) = images;
        /// The width; the space available up to 440 by default (`max-width: 440px`).
        width(width: f32) = crate::layout::bound(width);
        /// The host's controls in the header, after the resolve button (`headerActions`).
        header_actions(actions: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(actions));
        /// Draws a comment's body in place of its text; return `false` to draw the text after all.
        body(body: impl FnMut(&mut Ui, &ThreadComment) -> bool + 'a) = Some(Box::new(body));
        /// Draws a comment's reactions under its body, such as a reaction bar.
        reactions(reactions: impl FnMut(&mut Ui, &ThreadComment) + 'a) = Some(Box::new(reactions));
    }

    /// Draws the thread.
    pub fn show(self, ui: &mut Ui) -> CommentThreadResponse {
        crate::common::upright(ui, |ui| {
            crate::link_rules::LinkRules::new(self.link_schemes, self.web_links)
                .within(ui, |ui| self.show_upright(ui))
        })
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> CommentThreadResponse {
        crate::install_color_emoji(ui.ctx());
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(self.id_salt);
        let memory_id = id.with("memory");
        let mut memory: Memory = memory::load(ui.ctx(), memory_id).unwrap_or_default();
        let mut out = CommentThreadResponse {
            response: ui.response(),
            replied: None,
            resolve: None,
            edited: None,
            deleted: None,
            action: None,
            closed: false,
            expanded: None,
            cancel_activity: None,
            retry_activity: None,
            add_image: None,
            images: CommentComposerImagesResponse::default(),
            clicked_link: None,
        };

        // An editor opens in the pass after its choice: drawn in the same one, it would take the
        // key or the click that chose it (RC-COMMENT-THREAD-2.3).
        if let Some(id) = memory.opening.take()
            && let Some(comment) = self.comments.iter().find(|c| c.id == id)
        {
            memory.editors.insert(
                id,
                Editor {
                    draft: comment.text.clone(),
                    ..Editor::default()
                },
            );
        }
        // Outcomes of edits and deletions the host reports (RC-COMMENT-THREAD-2.3, 2.4).
        settle(&mut memory, self.comments);
        self.withdraw(&mut memory);

        let mut expanded = match &self.expanded {
            Some(value) => **value,
            None => *memory.expanded.get_or_insert(self.default_expanded),
        };
        if !self.collapsible {
            expanded = true;
        }
        let width = self
            .width
            .unwrap_or_else(|| ui.available_width().min(440.0));
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::COMMENT_THREAD.to_owned());
        // A selected thread lifts: `[data-selected] { background: raised; box-shadow: shadow }`.
        let fill = if self.resolved {
            theme.canvas()
        } else if self.selected {
            theme.raised()
        } else {
            theme.surface()
        };
        let shadow = if self.selected {
            rusty_theme::shadow(&theme)
        } else {
            egui::Shadow::NONE
        };
        // `.ui-comment-thread { gap: 8px; padding: 10px; border: 1px; border-radius }`.
        let frame = Frame::new()
            .fill(fill)
            .shadow(shadow)
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(tokens.radius))
            .inner_margin(Margin::same(10));
        let builder = UiBuilder::new()
            .accessibility_role(Role::Group)
            .accessibility_label(label);
        let response = ui
            .scope_builder(builder, |ui| {
                ui.set_max_width(width);
                let shown = frame.show(ui, |ui| {
                    ui.set_width((width - 22.0).max(0.0));
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    self.header(ui, id, &mut memory, &mut expanded, &mut out);
                    if expanded {
                        self.body_ui(ui, id, &mut memory, &mut out);
                    }
                });
                if self.selected {
                    let card = shown.response.rect;
                    let bar = Rect::from_min_max(
                        egui::pos2(card.left() + MARK_INSET, card.top() + PADDING),
                        egui::pos2(card.left() + MARK_INSET + MARK, card.bottom() - PADDING),
                    );
                    let round = rusty_theme::radius(MARK / 2.0);
                    ui.painter().rect_filled(bar, round, theme.accent());
                }
                // Resolve, Retry and Cancel go once pressed; a control near them takes the focus.
                crate::focus::recover(ui, id, shown.response.rect, None);
                let editor = id.with("editor");
                crate::focus::recover(ui, editor, shown.response.rect, memory.editor_menu);
            })
            .response;
        crate::common::access::placed(&response);
        out.response = response;

        if self.collapsible {
            if let Some(value) = self.expanded {
                if *value != expanded {
                    out.expanded = Some(expanded);
                    *value = expanded;
                }
            } else {
                if memory.expanded != Some(expanded) {
                    out.expanded = Some(expanded);
                }
                memory.expanded = Some(expanded);
            }
        }
        if memory.opening.is_some() {
            ui.ctx().request_repaint();
        }
        memory::store(ui.ctx(), memory_id, memory);
        out
    }

    /// The header: the author of a new thread, the expand toggle, the quote, the status, resolve,
    /// the host's controls, the menu and close.
    fn header(
        &mut self,
        ui: &mut Ui,
        id: egui::Id,
        memory: &mut Memory,
        expanded: &mut bool,
        out: &mut CommentThreadResponse,
    ) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let opener = self.comments.first();
        let opener_menu =
            self.first_in_menu && !self.read_only && opener.is_some_and(ThreadComment::has_menu);
        let reopen_in_menu =
            self.resolve_in_menu && self.resolved && self.resolvable && !self.read_only;
        let resolve_button = self.resolvable && !self.read_only && !reopen_in_menu;
        let has_menu = !self.menu.is_empty() || opener_menu || reopen_in_menu;
        let trailing = self.resolved
            || resolve_button
            || self.header_actions.is_some()
            || has_menu
            || self.closable;
        let author = self.author.clone().filter(|_| self.comments.is_empty());
        if !(self.collapsible || self.quote.is_some() || trailing || author.is_some()) {
            return;
        }
        if let Some((author, time)) = author {
            // `.ui-comment-thread__author { flex: 1 0 100% }`: a row of its own.
            self.identity(ui, &author, time.as_deref(), false, id.with("author"));
        }
        let row_height = Size::Sm.control_height(tokens);
        let full = ui.available_width();
        let trailing_width = if trailing {
            memory.trailing_width.unwrap_or(0.0)
        } else {
            0.0
        };
        let lead_width = (full - trailing_width - 8.0).max(full * 0.4);
        let top = ui.cursor().min;
        if self.collapsible && !*expanded {
            // Under the header's controls, so they keep their own presses (RC-COMMENT-THREAD-1.19).
            let card = Rect::from_min_size(top, vec2(full, row_height)).expand(PADDING);
            if ui.interact(card, id.with("unfold"), Sense::CLICK).clicked() {
                *expanded = true;
            }
        }
        // The lead: the toggle and the quote, wrapping in their part of the row.
        let lead = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(top, vec2(lead_width, f32::INFINITY)))
                .layout(Layout::left_to_right(Align::Min)),
        );
        let mut lead = lead;
        lead.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if self.collapsible {
            let mut open = *expanded;
            lead.allocate_ui_with_layout(
                vec2(row_height, row_height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(ExpandToggle::new(&mut open));
                },
            );
            *expanded = open;
        }
        if let Some(quote) = &self.quote {
            // `.ui-comment-thread__quote { padding: 2px 0; font-size: md }`. A collapsed thread
            // keeps its title to one line, cut with an ellipsis and whole in a tooltip
            // (RC-COMMENT-THREAD-1.22).
            let folded = self.collapsible && !*expanded;
            let room = lead.available_width();
            lead.allocate_ui_with_layout(
                vec2(room, row_height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.add_space(2.0);
                    let quote_response = if folded {
                        ui.add(
                            crate::Label::new(quote.clone())
                                .font_size(tokens.font_size_md)
                                .color(theme.text())
                                .truncate(true),
                        )
                    } else {
                        // The title wraps in its part of the row.
                        let job = egui::text::LayoutJob::simple(
                            quote.clone(),
                            theme.font(tokens.font_size_md, Weight::Regular),
                            theme.text(),
                            room,
                        );
                        ui.add(egui::Label::new(job).selectable(false))
                    };
                    // Only the pointer presses the quote: the toggle beside it is the tab stop.
                    if self.collapsible && quote_response.interact(Sense::CLICK).clicked() {
                        *expanded = !*expanded;
                    }
                },
            );
        }
        let lead_height =
            lead.min_rect()
                .height()
                .max(if self.collapsible || self.quote.is_some() {
                    row_height
                } else {
                    0.0
                });
        // The trailing controls, end-aligned by last frame's width.
        let mut trailing_height = 0.0;
        if trailing {
            let start = (top.x + full - trailing_width).max(top.x);
            let mut child = ui.new_child(crate::common::row_in(Rect::from_min_size(
                pos2(start, top.y),
                vec2(top.x + full - start, row_height),
            )));
            child.spacing_mut().item_spacing = vec2(8.0, 0.0);
            if self.resolved {
                self.status_chip(&mut child, id);
            }
            if resolve_button {
                let (text, glyph) = if self.resolved {
                    (strings::REOPEN, Glyph::ArrowUturnLeft)
                } else {
                    (strings::RESOLVE, Glyph::Check)
                };
                let button = if self.resolve_icon_only {
                    Button::icon(glyph, text)
                } else {
                    Button::new(text).start_glyph(glyph).variant(Variant::Ghost)
                }
                .size(Size::Sm)
                .pending(self.resolve_pending);
                // One id for both, so Resolve keeps its focus as it turns into Reopen.
                let place = UiBuilder::new().scope_id(id.with("resolve"));
                let button = child.scope_builder(place, |ui| ui.add(button)).inner;
                crate::focus::watch(&button, id);
                if button.clicked() && !self.resolve_pending {
                    out.resolve = Some(!self.resolved);
                }
            }
            if let Some(actions) = self.header_actions.take() {
                child.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    actions(ui);
                });
            }
            if has_menu {
                let trigger =
                    Button::icon(Glyph::EllipsisHorizontal, strings::MORE_ACTIONS).size(Size::Sm);
                let menu = self.menu.clone();
                let mut chosen = None;
                child.push_id(id.with("menu"), |ui| {
                    DropdownMenu::from_button(trigger).show(ui, |menu_ui| {
                        if opener_menu && let Some(opener) = opener {
                            chosen = comment_menu(menu_ui, opener, memory, self.read_only);
                        }
                        if reopen_in_menu
                            && menu_ui
                                .add(MenuItem::new(strings::REOPEN).glyph(Glyph::ArrowUturnLeft))
                                .clicked()
                        {
                            chosen = Some(MenuChoice::Reopen);
                        }
                        if let Some(entry) = show_entries(menu_ui, &menu) {
                            chosen = Some(MenuChoice::Thread(entry));
                        }
                    });
                });
                match chosen {
                    Some(MenuChoice::Reopen) => out.resolve = Some(false),
                    Some(MenuChoice::Thread(entry)) => {
                        out.action = Some(ThreadAction {
                            comment: None,
                            id: entry,
                        });
                    }
                    Some(choice) => {
                        if let Some(opener) = opener {
                            self.apply_choice(choice, opener, memory, out);
                            if !*expanded {
                                *expanded = true;
                            }
                        }
                    }
                    None => {}
                }
            }
            if self.closable {
                let close = Button::icon(Glyph::XMark, strings::CLOSE).size(Size::Sm);
                if child
                    .push_id(id.with("close"), |ui| ui.add(close))
                    .inner
                    .clicked()
                {
                    out.closed = true;
                }
            }
            let drawn = child.min_rect().width();
            let first = memory.trailing_width.replace(drawn).is_none();
            if (drawn - trailing_width).abs() > 0.5 {
                crate::common::lay_out_again(ui.ctx(), first, "a comment thread's controls");
            }
            trailing_height = row_height;
        }
        ui.allocate_space(vec2(full, lead_height.max(trailing_height)));
    }

    /// The Resolved chip: a success badge, or its glyph alone named and with a tooltip.
    fn status_chip(&self, ui: &mut Ui, id: egui::Id) {
        if self.status_icon_only {
            let badge = ui.add(
                Badge::new("")
                    .tone(Tone::Success)
                    .glyph(Glyph::Check)
                    .size(Size::Sm),
            );
            let chip = ui.interact(
                badge.rect,
                id.with("status"),
                Sense::FOCUSABLE | Sense::hover(),
            );
            crate::common::access::info_labeled(&chip, Role::Image, true, strings::RESOLVED);
            crate::tooltip(chip, strings::RESOLVED);
        } else {
            ui.add(
                Badge::new(strings::RESOLVED)
                    .tone(Tone::Success)
                    .size(Size::Sm),
            );
        }
    }

    /// The comments, the activity, the error and the composer.
    fn body_ui(
        &mut self,
        ui: &mut Ui,
        id: egui::Id,
        memory: &mut Memory,
        out: &mut CommentThreadResponse,
    ) {
        let theme = Theme::of(ui);
        let comments = self.comments;
        // Which replies show: the opener, then the latest `visible_replies`, unless revealed or a
        // hidden reply is being edited, confirmed or highlighted (RC-COMMENT-THREAD-1.5).
        let hidden = match self.visible_replies {
            Some(limit) if !memory.show_all && comments.len().saturating_sub(1) > limit => {
                let start = 1;
                let end = comments.len() - limit;
                let busy = slice_part(comments, start..end).iter().any(|c| {
                    memory.editors.contains_key(&c.id)
                        || memory.confirm.as_deref() == Some(c.id.as_str())
                        || memory.deleting.as_deref() == Some(c.id.as_str())
                        || self.highlighted == Some(c.id.as_str())
                });
                if busy {
                    memory.show_all = true;
                    None
                } else {
                    Some(start..end)
                }
            }
            _ => None,
        };
        let highlight_changed = memory.highlighted.as_deref() != self.highlighted;
        if highlight_changed {
            memory.highlighted = self.highlighted.map(str::to_owned);
        }
        if !comments.is_empty() {
            ui.scope(|ui| {
                // `.ui-comment-thread__comments { gap: 10px }`.
                ui.spacing_mut().item_spacing.y = 10.0;
                for (index, comment) in comments.iter().enumerate() {
                    if let Some(range) = &hidden {
                        if index == range.start {
                            let indent = if self.indent_replies { 32.0 } else { 0.0 };
                            ui.horizontal(|ui| {
                                ui.add_space(indent);
                                let button = Button::new(strings::show_more_replies(range.len()))
                                    // `.ui-comment-thread__show-more`.
                                    .content_color(theme.accent_ink())
                                    .variant(Variant::Ghost)
                                    .size(Size::Sm);
                                if ui
                                    .push_id(id.with("more"), |ui| ui.add(button))
                                    .inner
                                    .clicked()
                                {
                                    memory.show_all = true;
                                    memory.focus_reply =
                                        comments.get(range.start).map(|comment| comment.id.clone());
                                }
                            });
                        }
                        if range.contains(&index) {
                            continue;
                        }
                    }
                    let indent = if self.indent_replies && index > 0 {
                        32.0
                    } else {
                        0.0
                    };
                    let backdrop = ui.painter().add(egui::Shape::Noop);
                    let item = ui.horizontal(|ui| {
                        ui.add_space(indent);
                        ui.vertical(|ui| {
                            self.comment_ui(ui, id, comment, index == 0, memory, out);
                        })
                        .response
                    });
                    // A grid item: the comment takes the thread's whole width.
                    let rect = egui::Rect::from_x_y_ranges(
                        item.inner.rect.left()..=ui.max_rect().right(),
                        item.inner.rect.y_range(),
                    );
                    if self.highlighted == Some(comment.id.as_str()) {
                        // `.ui-comment-thread__item[data-highlighted] { background: highlight;
                        // border-radius }`.
                        ui.painter().set(
                            backdrop,
                            egui::Shape::rect_filled(
                                rect.expand(4.0),
                                rusty_theme::radius(theme.tokens.radius),
                                theme.tokens.highlight.color(),
                            ),
                        );
                        if highlight_changed {
                            ui.scroll_to_rect(rect, None);
                        }
                    }
                    // A revealed reply takes focus, programmatically only.
                    let item_id = id.with(("item", &comment.id));
                    let revealed = memory.focus_reply.as_deref() == Some(comment.id.as_str());
                    if revealed || ui.memory(|m| m.has_focus(item_id)) {
                        let response = ui.interact(rect, item_id, Sense::FOCUSABLE);
                        if revealed {
                            response.request_focus();
                            response.scroll_to_me(None);
                            memory.focus_reply = None;
                        }
                    }
                }
            });
        }

        // Activity rows (RC-COMMENT-THREAD-1.12).
        if !self.activity.is_empty() {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for row in self.activity {
                    activity_row(ui, id, row, out);
                }
            });
            let status = self
                .activity
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let (rect, _) = ui.allocate_exact_size(vec2(0.0, 0.0), Sense::hover());
            let status_response = ui.interact(rect, id.with("activity-status"), Sense::hover());
            crate::common::access::info_labeled(&status_response, Role::Status, true, &status);
            accesskit_node(ui.ctx(), status_response.id, &mut |node| {
                node.set_live(accesskit::Live::Polite);
            });
        }

        if let Some(error) = self.error.as_deref().filter(|e| !e.is_empty()) {
            InlineError::new(error).show(ui);
        }

        let open = !self.read_only
            && self
                .reply
                .as_ref()
                .is_none_or(|reply| !reply.only_when_selected || self.selected);
        // The host's composer (RC-COMMENT-THREAD-1.21).
        if let Some(composer) = self.composer.take() {
            if open && (!self.resolved || self.keeps_composer) {
                composer_divider(ui, &theme);
                composer(ui);
            }
            return;
        }

        // The composer (RC-COMMENT-THREAD-1.2, 1.9, 1.18).
        if open && let Some(reply) = self.reply.clone() {
            let new_thread = self.comments.is_empty();
            let label = reply.label.clone().unwrap_or_else(|| {
                if new_thread {
                    strings::ADD_COMMENT
                } else {
                    strings::REPLY
                }
                .to_owned()
            });
            let submit = reply.submit_label.clone().unwrap_or_else(|| {
                if new_thread {
                    strings::COMMENT
                } else {
                    strings::REPLY
                }
                .to_owned()
            });
            let mut composer = CommentComposer::new(id.with("reply"))
                .label(label)
                .submit_label(submit)
                .submission(reply.submission)
                .persist(reply.persist)
                .actions_on_focus(reply.actions_on_focus)
                .min_rows(reply.min_rows.unwrap_or(2));
            if let Some(placeholder) = reply.placeholder {
                composer = composer.placeholder(placeholder);
            }
            if let Some(search) = self.mentions.as_mut() {
                composer = composer.mentions(&mut **search);
            }
            composer = composer_images(
                composer,
                (self.images, self.uploads),
                &mut self.insert,
                &ThreadComposerKey::Reply,
            );
            // A resolved thread takes no new reply, but keeps one under way (RC-COMMENT-THREAD-1.4).
            if self.resolved && !self.keeps_composer && !composer.is_used(ui) {
                return;
            }
            composer_divider(ui, &theme);
            let shown = composer.show(ui);
            out.replied = shown.submitted;
            take_image_events(out, ThreadComposerKey::Reply, shown.images);
        }
    }

    /// The author row: avatar, name, and the live time with the edited marker under it.
    fn identity(
        &self,
        ui: &mut Ui,
        author: &CommentAuthor,
        time: Option<&str>,
        edited: bool,
        id: egui::Id,
    ) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        ui.push_id(id, |ui| {
            ui.horizontal(|ui| {
                // `UserIdentity size="sm"`: 8 px between avatar and text.
                let side = crate::people::avatar_side(Size::Sm);
                let line = |size, weight| crate::people::row_height(ui, &theme.font(size, weight));
                let mut expected = line(tokens.font_size_md, Weight::Strong);
                if time.is_some() || edited {
                    expected += line(tokens.font_size_sm, Weight::Regular);
                }
                let text = |ui: &mut Ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // The time's row is as tall as its text, not as a control.
                    ui.spacing_mut().interact_size.y = 0.0;
                    ui.add(
                        crate::Label::new(author.name.clone())
                            .font_size(tokens.font_size_md)
                            .weight(Weight::Strong)
                            .truncate(true),
                    );
                    if time.is_some() || edited {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            // `.ui-comment-thread-reply__time { color: var(--ref-muted) }`.
                            ui.visuals_mut().override_text_color = Some(theme.muted());
                            if let Some(time) = time {
                                ui.add(
                                    RelativeTime::new(time, self.now)
                                        .on_clock(self.clock.clone())
                                        .font_size(tokens.font_size_sm),
                                );
                            }
                            if edited {
                                // `.ui-comment-thread-reply__edited::before { content: '· ' }`.
                                let text = if time.is_some() {
                                    format!(" \u{b7} {}", strings::EDITED)
                                } else {
                                    strings::EDITED.to_owned()
                                };
                                ui.add(
                                    crate::Label::new(text)
                                        .font_size(tokens.font_size_sm)
                                        .color(theme.muted()),
                                );
                            }
                        });
                    }
                };
                crate::people::beside_picture(ui, (side, 8.0, expected), text, |ui| {
                    ui.add(author.avatar(Size::Sm))
                });
            })
            .response
        })
        .inner
    }

    /// One comment: its header with the menu, then its body or editor, reactions and error.
    fn comment_ui(
        &mut self,
        ui: &mut Ui,
        id: egui::Id,
        comment: &ThreadComment,
        first: bool,
        memory: &mut Memory,
        out: &mut CommentThreadResponse,
    ) {
        // The comment's own scope keeps what the host draws in two comments apart.
        let comment_id = id.with(("comment", &comment.id));
        let builder = UiBuilder::new()
            .scope_id(comment_id)
            .accessibility_role(Role::Article)
            .accessibility_label(comment.author.name.clone());
        crate::common::access::scope(ui, builder, |ui| {
            // `.ui-comment-thread-reply { gap: 2px }`.
            ui.spacing_mut().item_spacing.y = 2.0;
            let width = ui.available_width();
            let menu_here = comment.has_menu() && !self.read_only && !(first && self.first_in_menu);
            let top = ui.cursor().min;
            let header = self.identity(
                ui,
                &comment.author,
                comment.time.as_deref(),
                comment.edited,
                comment_id.with("author"),
            );
            let mut menu_button = None;
            if menu_here {
                let size = Size::Sm.control_height(Theme::of(ui).tokens);
                let rect = Rect::from_min_size(
                    pos2(
                        top.x + width - size,
                        top.y + (header.rect.height() - size).max(0.0) / 2.0,
                    ),
                    vec2(size, size),
                );
                let mut child = ui.new_child(crate::common::row_in(rect));
                let trigger = Button::icon(Glyph::EllipsisHorizontal, strings::COMMENT_ACTIONS)
                    .size(Size::Sm);
                let mut chosen = None;
                child.scope_builder(
                    crate::common::keyed(&child, comment_id.with("menu")),
                    |ui| {
                        let (button, _) = DropdownMenu::from_button(trigger).show(ui, |menu| {
                            chosen = comment_menu(menu, comment, memory, self.read_only);
                        });
                        menu_button = Some(button.id);
                    },
                );
                if let Some(choice) = chosen {
                    self.apply_choice(choice, comment, memory, out);
                }
            }
            // `padding-inline-start: --ref-comment-thread-indent (32px)`.
            ui.horizontal(|ui| {
                ui.add_space(32.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if memory.editors.contains_key(&comment.id) {
                        self.editor_ui(ui, comment_id, comment, memory, out);
                        if ui.memory(egui::Memory::focused).is_some_and(|focused| {
                            let widget = ui.ctx().read_response(focused);
                            widget.is_some_and(|widget| ui.min_rect().contains_rect(widget.rect))
                        }) {
                            memory.editor_menu = menu_button;
                        }
                        crate::focus::watch_area(ui, ui.min_rect(), id.with("editor"));
                    } else {
                        let drawn = match self.body.as_mut() {
                            Some(body) => body(ui, comment),
                            None => false,
                        };
                        if !drawn {
                            let mut text = CommentText::new(&comment.text)
                                .format(comment.format)
                                .math(self.math)
                                .markup_images(self.markup_images)
                                .id_salt(comment_id.with("text"));
                            #[cfg(feature = "math")]
                            if let Some(renderer) = self.math_renderer {
                                text = text.math_renderer(renderer);
                            }
                            if let Some(card) = self.mention_card.as_mut() {
                                text = text.mention_card(&mut **card);
                            }
                            if let Some(resolve) = self.images {
                                text = text.images(resolve);
                            }
                            text = text.tokens(&comment.tokens);
                            if let Some(resolve) = self.references {
                                text = text.references(resolve);
                            }
                            if let Some(link) = text.show(ui).clicked_link {
                                out.clicked_link = Some(link);
                            }
                        }
                        if let Some(reactions) = self.reactions.as_mut() {
                            reactions(ui, comment);
                        }
                    }
                    if memory.delete_failed.contains(&comment.id) {
                        InlineError::new(comment.failure()).show(ui);
                    }
                });
            });
            // The delete confirmation (RC-COMMENT-THREAD-2.4).
            if memory.confirm.as_deref() == Some(comment.id.as_str()) {
                let mut open = true;
                let pending = memory.deleting.as_deref() == Some(comment.id.as_str())
                    && comment.delete == Submission::Pending;
                let failed = comment.delete == Submission::Failed;
                let outcome =
                    ConfirmDialog::new(comment_id.with("confirm"), strings::DELETE_COMMENT)
                        .message(strings::DELETE_COMMENT_MESSAGE)
                        .tone(Tone::Danger)
                        .confirm_label(strings::DELETE)
                        .pending(pending)
                        .error(failed.then(|| comment.failure()))
                        .show(ui.ctx(), &mut open);
                match outcome {
                    Some(ConfirmOutcome::Confirm) if !pending => {
                        out.deleted = Some(comment.id.clone());
                        memory.deleting = Some(comment.id.clone());
                    }
                    Some(ConfirmOutcome::Cancel) => memory.confirm = None,
                    _ => {}
                }
                if !open {
                    memory.confirm = None;
                }
            }
        });
    }

    /// Closes the editors and the delete confirmation the reader may no longer use, but for a save
    /// under way (RC-COMMENT-THREAD-2.6).
    fn withdraw(&self, memory: &mut Memory) {
        if memory.editors.is_empty() && memory.confirm.is_none() {
            return;
        }
        let comment = |id: &str| self.comments.iter().find(|comment| comment.id == id);
        memory.editors.retain(|id, editor| {
            editor.awaiting.is_some()
                || !self.read_only && comment(id).is_some_and(|comment| comment.editable)
        });
        let _ = memory.confirm.take_if(|id| {
            self.read_only
                || comment(id).is_none_or(|comment| {
                    !comment.deletable || !comment.confirms_delete.unwrap_or(self.confirms_delete)
                })
        });
    }

    /// A comment's editor in place: a focused composer holding its text (RC-COMMENT-THREAD-2.3).
    fn editor_ui(
        &mut self,
        ui: &mut Ui,
        comment_id: egui::Id,
        comment: &ThreadComment,
        memory: &mut Memory,
        out: &mut CommentThreadResponse,
    ) {
        let Some(editor) = memory.editors.get_mut(&comment.id) else {
            return;
        };
        let submission = if editor.awaiting.is_some() {
            comment.save
        } else {
            Submission::Idle
        };
        let mut composer = CommentComposer::new(comment_id.with("editor"))
            .value(&mut editor.draft)
            .label(strings::EDIT_COMMENT)
            .submit_label(strings::SAVE)
            .submission(submission)
            .failure_alert(false)
            .cancellable(true)
            .auto_focus(!editor.started)
            .enabled(comment.delete != Submission::Pending);
        editor.started = true;
        if let Some(search) = self.mentions.as_mut() {
            composer = composer.mentions(&mut **search);
        }
        let key = ThreadComposerKey::Comment(comment.id.clone());
        composer = composer_images(
            composer,
            (self.images, self.uploads),
            &mut self.insert,
            &key,
        );
        let mut shown = composer.show(ui);
        take_image_events(out, key, std::mem::take(&mut shown.images));
        if shown.changed {
            editor.failed = false;
        }
        if editor.failed {
            InlineError::new(comment.failure()).show(ui);
        }
        if let Some(text) = shown.submitted {
            editor.awaiting = Some(text.clone());
            editor.failed = false;
            out.edited = Some((comment.id.clone(), text));
        }
        if shown.cancelled {
            memory.editors.remove(&comment.id);
        }
    }

    /// Carries a menu choice out.
    fn apply_choice(
        &self,
        choice: MenuChoice,
        comment: &ThreadComment,
        memory: &mut Memory,
        out: &mut CommentThreadResponse,
    ) {
        match choice {
            MenuChoice::Edit => memory.opening = Some(comment.id.clone()),
            MenuChoice::Delete => {
                if comment.confirms_delete.unwrap_or(self.confirms_delete) {
                    memory.confirm = Some(comment.id.clone());
                } else {
                    memory.delete_failed.remove(&comment.id);
                    memory.deleting = Some(comment.id.clone());
                    out.deleted = Some(comment.id.clone());
                }
            }
            MenuChoice::Comment(entry) => {
                out.action = Some(ThreadAction {
                    comment: Some(comment.id.clone()),
                    id: entry,
                });
            }
            MenuChoice::Thread(_) | MenuChoice::Reopen => {}
        }
    }
}

/// What a menu row chose.
enum MenuChoice {
    Edit,
    Delete,
    Comment(String),
    Thread(String),
    Reopen,
}

/// A comment's menu: Edit, Delete, then the host's entries (RC-COMMENT-THREAD-2.2).
fn comment_menu(
    menu: &mut crate::Menu<'_>,
    comment: &ThreadComment,
    memory: &Memory,
    read_only: bool,
) -> Option<MenuChoice> {
    if read_only {
        return None;
    }
    let busy = memory.deleting.as_deref() == Some(comment.id.as_str())
        || memory
            .editors
            .get(&comment.id)
            .is_some_and(|editor| editor.awaiting.is_some());
    let mut chosen = None;
    if comment.editable
        && menu
            .add(
                MenuItem::new(strings::EDIT)
                    .glyph(Glyph::PencilSquare)
                    .enabled(!busy && !memory.editors.contains_key(&comment.id)),
            )
            .clicked()
    {
        chosen = Some(MenuChoice::Edit);
    }
    if comment.deletable
        && menu
            .add(
                MenuItem::new(strings::DELETE)
                    .glyph(Glyph::Trash)
                    .tone(Tone::Danger)
                    .enabled(!busy),
            )
            .clicked()
    {
        chosen = Some(MenuChoice::Delete);
    }
    if let Some(entry) = show_entries(menu, &comment.menu) {
        chosen = Some(MenuChoice::Comment(entry));
    }
    chosen
}

/// The line above the composer and the room under it
/// (`.ui-comment-thread__composer { padding-top: 8px; border-top: 1px }`).
fn composer_divider(ui: &mut Ui, theme: &Theme) {
    let top = ui.cursor().min.y;
    let line = ui.max_rect().x_range();
    ui.painter()
        .hline(line, top, Stroke::new(1.0, theme.border()));
    ui.add_space(8.0 - ui.spacing().item_spacing.y + 8.0);
}

/// Sees reported saves and deletions through: an accepted save closes its unchanged editor, a
/// failed one keeps it with the error; a deletion closes its confirmation.
fn settle(memory: &mut Memory, comments: &[ThreadComment]) {
    if memory.editors.is_empty() && memory.deleting.is_none() && memory.delete_failed.is_empty() {
        return;
    }
    let by_id: HashMap<&str, &ThreadComment> =
        comments.iter().map(|c| (c.id.as_str(), c)).collect();
    memory.editors.retain(|id, editor| {
        let Some(comment) = by_id.get(id.as_str()) else {
            return false;
        };
        let Some(sent) = editor.awaiting.clone() else {
            return true;
        };
        match comment.save {
            Submission::Pending => true,
            Submission::Failed => {
                editor.awaiting = None;
                editor.failed = true;
                true
            }
            Submission::Idle => {
                editor.awaiting = None;
                editor.draft != sent
            }
        }
    });
    if let Some(id) = memory.deleting.clone() {
        match by_id.get(id.as_str()).map(|c| c.delete) {
            Some(Submission::Pending) => {}
            Some(Submission::Failed) => {
                memory.deleting = None;
                if memory.confirm.as_deref() != Some(id.as_str()) {
                    memory.delete_failed.insert(id);
                }
            }
            _ => {
                memory.deleting = None;
                if memory.confirm.as_deref() == Some(id.as_str()) {
                    memory.confirm = None;
                }
            }
        }
    }
    memory
        .delete_failed
        .retain(|id| by_id.contains_key(id.as_str()));
}

/// An activity row: a spinner for pending and typing, the label, Cancel and Retry.
fn activity_row(ui: &mut Ui, id: egui::Id, row: &ThreadActivity, out: &mut CommentThreadResponse) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let color = if row.kind == ActivityKind::Error {
        tokens.danger.color()
    } else {
        theme.muted()
    };
    ui.scope_builder(
        crate::common::keyed(ui, id.with(("activity", &row.key))),
        |ui| {
            ui.horizontal(|ui| {
                // `.ui-comment-thread__activity-item { gap: 6px; font-size: sm }`.
                ui.spacing_mut().item_spacing.x = 6.0;
                if row.kind != ActivityKind::Error {
                    ui.add(Spinner::new().size(tokens.font_size_sm).color(color));
                }
                ui.add(
                    crate::Label::new(row.label.clone())
                        .font_size(tokens.font_size_sm)
                        .color(color),
                );
                let mut offer = |label: &str| {
                    let button = Button::new(label).variant(Variant::Ghost).size(Size::Xs);
                    let button = ui.add(button);
                    crate::focus::watch(&button, id);
                    button.clicked()
                };
                if row.cancellable && offer(strings::CANCEL) {
                    out.cancel_activity = Some(row.key.clone());
                }
                if row.retryable && offer(strings::RETRY) {
                    out.retry_activity = Some(row.key.clone());
                }
            });
        },
    );
}

/// Gives a composer the thread's images, and the images to put into it this frame.
fn composer_images<'c>(
    mut composer: CommentComposer<'c>,
    (images, uploads): (Option<ImageResolver<'c>>, &'c [ImageUpload]),
    insert: &mut Option<(ThreadComposerKey, Vec<CommentImageData>)>,
    key: &ThreadComposerKey,
) -> CommentComposer<'c> {
    if let Some(resolve) = images {
        composer = composer.images(resolve).uploads(uploads);
        if insert.as_ref().is_some_and(|(target, _)| target == key)
            && let Some((_, images)) = insert.take()
        {
            composer = composer.insert_images(images);
        }
    }
    composer
}

/// Adds what a composer reported about images to the thread's response.
fn take_image_events(
    out: &mut CommentThreadResponse,
    key: ThreadComposerKey,
    images: CommentComposerImagesResponse,
) {
    if images.add_image {
        out.add_image = Some(key);
    }
    out.images.dropped.extend(images.dropped);
    out.images.refused += images.refused;
    out.images.retried.extend(images.retried);
    out.images.dropped_uploads.extend(images.dropped_uploads);
    out.images.add_image |= images.add_image;
}
