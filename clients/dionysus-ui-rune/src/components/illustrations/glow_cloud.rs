//! Glow cloud: a small coloured cloud with eyes, a white glow along its edge that reaches further in
//! at the top.

use super::cloud::{Cloud, CloudState, Paint, Sky, cloud, sky};
use crate::render::Skin;
use rune::{Color, El};

/// The drawing; a builder that ends in [`GlowCloud::build`].
pub struct GlowCloud<'a, S> {
    cloud: Cloud<'a, S>,
}

cloud!(GlowCloud, Sky::Warm, "A glowing cloud with eyes that floats, looks around and blinks", paint);

fn paint<S>(k: &Skin, c: &Cloud<'_, S>) -> Paint {
    let [top, bottom] = sky(k, c.sky);
    let (halo, edge) = if c.background { (Color::WHITE.alpha(0.5), Color::WHITE.alpha(0.3)) } else { (bottom.alpha(0.3), top.alpha(0.4)) };
    let (body, heart) = (bottom.mix(top, 0.25), bottom.mix(top, 0.6));
    Paint { halo, edge, rim: Color::WHITE.mix(bottom, 0.03), inside: ([120.0, 140.0], 0.88, 4.0), body: [body, heart], shine: 0.32, eyes: [Color::WHITE, Color::WHITE.mix(bottom, 0.2)], eye_shade: top.alpha(0.45) }
}
