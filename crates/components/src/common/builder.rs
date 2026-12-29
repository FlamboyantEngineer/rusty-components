//! Builder setters, said in a line each.

/// The setters of a builder, in its `impl` block: each sets one field to its argument and hands
/// the builder back.
///
/// ```ignore
/// setters! {
///     /// The surface.
///     variant(variant: CardVariant) = variant;
///     /// Supporting text under the title.
///     description(text: impl Into<String>) = Some(text.into());
///     /// Where the label sits.
///     label_layout(layout: LabelLayout) => options.layout = layout;
/// }
/// ```
///
/// The field is the one of the setter's name, or the one after `=>`. The value is any expression
/// of the argument, so a setter that converts or bounds it fits too. A setter that needs the old
/// value of a field, sets two fields, takes two arguments or has a type parameter is written out as
/// a function.
macro_rules! setters {
    ($(
        $(#[$meta:meta])*
        $name:ident($arg:ident: $ty:ty) $(=> $($path:ident).+)? = $value:expr;
    )*) => {
        $(
            $(#[$meta])*
            pub fn $name(mut self, $arg: $ty) -> Self {
                $crate::common::set_field!(self, $name $(=> $($path).+)?, $value);
                self
            }
        )*
    };
}
pub(crate) use setters;

/// Sets the field a line of [`setters!`] names.
macro_rules! set_field {
    ($this:ident, $name:ident, $value:expr) => {
        $this.$name = $value
    };
    ($this:ident, $name:ident => $($path:ident).+, $value:expr) => {
        $this.$($path).+ = $value
    };
}
pub(crate) use set_field;

/// The setters of a builder that holds another one in its field `$field`: each hands its argument
/// to the setter of the same name there.
macro_rules! forward_setters {
    ($field:ident: $( $(#[$meta:meta])* $name:ident($arg:ident: $ty:ty); )*) => { $(
        $(#[$meta])*
        pub fn $name(mut self, $arg: $ty) -> Self {
            self.$field = self.$field.$name($arg);
            self
        }
    )* };
}
pub(crate) use forward_setters;
