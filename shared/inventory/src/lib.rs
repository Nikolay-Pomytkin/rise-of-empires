//! Stands in for the crate `inventory` (see `[patch.crates-io]` in the
//! workspace's `Cargo.toml`), and lists nothing.
//!
//! Every type Bevy derives `Reflect` for, some 650 in this game, submits itself
//! to a list, so that an app can register them all at once. Only an app with
//! Bevy's feature `reflect_auto_register` ever reads the list, and the game
//! isn't one. But whatever is on it stays in the program with all of the
//! type's code, and there is no feature to leave the list out: a dozen of
//! Bevy's crates take `bevy_reflect` with its default features.
#![no_std]

use core::convert::Infallible;
use core::marker::PhantomData;

/// Submits a value to the list: does nothing.
#[macro_export]
macro_rules! submit {
    ($($value:tt)*) => {};
}

/// Declares a type whose values can be listed: there is nothing to do.
#[macro_export]
macro_rules! collect {
    ($listed:ty) => {};
}

/// Everything of a type that was submitted, which is nothing. As in the real
/// crate it is written `inventory::iter::<T>`, without parentheses.
#[allow(non_camel_case_types)]
pub enum Nothing<T: 'static> {
    iter,
    #[doc(hidden)]
    Never(Infallible, PhantomData<T>),
}

pub use Nothing::iter;

impl<T> IntoIterator for Nothing<T> {
    type Item = &'static T;
    type IntoIter = core::iter::Empty<&'static T>;

    fn into_iter(self) -> Self::IntoIter {
        core::iter::empty()
    }
}
