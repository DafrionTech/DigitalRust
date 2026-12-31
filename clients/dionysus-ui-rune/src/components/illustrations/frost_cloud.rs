//! Frost cloud: a small white cloud with eyes in a coloured sky, frosted and a little see-through,
//! its eyes cut out of it down to the sky.

use super::cloud::{Cloud, CloudState, Paint, Sky, cloud, sky};
use crate::render::Skin;
use rune::{Color, El};

/// The drawing; a builder that ends in [`FrostCloud::build`].
pub struct FrostCloud<'a, S> {
    cloud: Cloud<'a, S>,
}

cloud!(FrostCloud, Sky::Accent, "A frosted white cloud with eyes that floats, looks around and blinks", paint);

fn paint<S>(k: &Skin, c: &Cloud<'_, S>) -> Paint {
    let [top, bottom] = sky(k, c.sky);
    let (halo, edge) = if c.background { (Color::WHITE.alpha(0.6), Color::WHITE.alpha(0.5)) } else { (bottom.alpha(0.3), top.alpha(0.4)) };
    let tint = Color::WHITE.mix(bottom, 0.26);
    Paint { halo, edge, rim: Color::WHITE, inside: ([104.0, 156.0], 0.68, 10.0), body: [tint, tint.alpha(0.0)], shine: 0.75, eyes: [top.mix(bottom, 0.55), bottom.mix(Color::WHITE, 0.12)], eye_shade: top.alpha(0.5) }
}
