//! Scorer plugins (E9, D1402–D1411): the pure halves of a plugin score. [`request`] turns an
//! entry's rendered `of` and keys into `scorer/score` params, [`media`] an image or audio `of`
//! into what the plugin is sent, and [`answer`] the plugin's answer into a [`super::Scored`].

mod answer;
mod media;
mod request;
