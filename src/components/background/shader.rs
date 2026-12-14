//! The grid as a fragment shader.
//!
//! Every variant is evaluated per pixel from the live pan and zoom, so the
//! grid follows a gesture without a repaint, covers the whole canvas at any
//! drag length, and needs no mark budget. It is the reference's SVG
//! `<pattern>` model with the pattern evaluated in the fragment instead of
//! tiled by a compositor.
//!
//! The canvas painter stays as the fallback for a platform without shaders, or
//! a build whose `shader` feature is off. A source this build's compiler
//! refuses is logged once and cached, and the canvas then paints instead; a
//! compiled program the device still refuses at draw time is logged through
//! the layer's `on_error`, which paints the canvas instead (see
//! `background_grid` in the flow view overlays).
//!
//! `on_ready` and `render_scale` stay unwired on purpose: nothing waits on
//! the grid's first frame, and every mark is already sized in screen points
//! (`nsh.scale` only sets the antialias width), so a lower render scale
//! would only soften the marks.

use nsh_core::color::Hsla;
use nsh_core::element::AnimatedNode;
use nsh_core::shader::{Shader, ShaderError};

use super::{BackgroundVariant, variant_thickness};

/// The program for every variant.
///
/// `phase` is the negated screen-space pattern origin, so `p + phase` is a
/// multiple of `spacing` at a pattern point. All sizes are screen points, so a
/// mark keeps its size whatever the zoom. Distances are signed so one
/// antialiased coverage term serves a disc and a line alike.
const GRID_SOURCE: &str = r"
struct Uniforms {
    phase_x: f32,
    phase_y: f32,
    spacing: f32,
    size: f32,
    arm: f32,
    mode: f32,
    pad0: f32,
    pad1: f32,
    ink: vec4f,
    fill: vec4f
}

fn shade(uv: vec2f) -> vec4f {
    let p = uv * nsh.size + vec2f(uniforms.phase_x, uniforms.phase_y);
    let s = max(uniforms.spacing, 0.0001);

    // The signed offset from the nearest pattern point, in screen points.
    let cell = (fract(p / s) - vec2f(0.5)) * s;
    let px = max(1.0 / nsh.scale, 0.0001);

    // A dot keeps two and a half screen points, so it stays legible when the
    // view zooms out; a line and a cross arm need only one.
    var floor_size: f32 = 1.0;
    if (uniforms.mode < 0.5) {
        floor_size = 2.5;
    }
    let half = max(uniforms.size, floor_size) * 0.5;

    var d: f32 = 1.0e9;

    if (uniforms.mode < 0.5) {
        // Dots: a disc at every pattern point.
        d = length(cell) - half;
    } else if (uniforms.mode < 1.5) {
        // Lines: one hairline per axis through every pattern point.
        d = min(abs(cell.x), abs(cell.y)) - half;
    } else {
        // Cross: a flat plus per point — two boxes of `size` thickness whose
        // arms end flat at `arm` from the center, with no cap bulging past
        // it, matching the canvas painter's butt-capped strokes. The arm
        // keeps at least two screen points so a zoomed-out cross still
        // reads as a plus instead of collapsing into a dot.
        let arm = max(uniforms.arm, max(half, 2.0));
        let qx = abs(cell.x);
        let qy = abs(cell.y);
        let horiz = length(vec2f(max(qx - arm, 0.0), max(qy - half, 0.0)))
            + min(max(qx - arm, qy - half), 0.0);
        let vert = length(vec2f(max(qx - half, 0.0), max(qy - arm, 0.0)))
            + min(max(qx - half, qy - arm), 0.0);
        d = min(horiz, vert);
    }

    let a = 1.0 - smoothstep(-px, px, d);
    // Mix in premultiplied space, then unpremultiply: the result stays
    // straight alpha (the shader convention), but mixing the straight
    // colors directly would blend toward the fill's rgb where coverage
    // is partial — with a transparent fill that rgb is black, so every
    // mark edge darkened into a visible ring around a flat center.
    let alpha = mix(uniforms.fill.a, uniforms.ink.a, a);
    if (alpha <= 0.0001) {
        return vec4f(0.0);
    }
    let rgb = mix(uniforms.fill.rgb * uniforms.fill.a, uniforms.ink.rgb * uniforms.ink.a, a) / alpha;
    return vec4f(rgb, alpha);
}
";

/// The compiled grid program, when this build can compile shaders.
///
/// # Errors
///
/// Returns the compiler's refusal when this build cannot compile shaders or
/// the grid source itself is broken.
pub(crate) fn grid_shader() -> Result<Shader, ShaderError> {
    compile_grid(GRID_SOURCE)
}

/// Compiles `source` as a grid program.
///
/// This thin wrapper over [`Shader::compile`] exists so a test can compile a
/// broken source and still see the diagnostic.
///
/// # Errors
///
/// Returns the compiler's refusal when this build cannot compile shaders or
/// `source` itself is broken.
pub(crate) fn compile_grid(source: &str) -> Result<Shader, ShaderError> {
    Shader::compile(source)
}

/// The prefix of nsh-core's native no-compiler sentinel: the build has no
/// `shader` feature.
const NO_COMPILER_NATIVE: &str = "this build has no shader compiler";

/// The prefix of nsh-core's web no-compiler sentinel: the runtime linked no
/// compiler.
const NO_COMPILER_WEB: &str = "this web runtime has no shader compiler";

/// Whether `error` only says this build has no shader compiler at all.
///
/// Both sentinel messages come from nsh-core: the native build refuses with
/// [`NO_COMPILER_NATIVE`] when its `shader` feature is off, and the web
/// runtime refuses with [`NO_COMPILER_WEB`] when no compiler was linked.
/// Either way the canvas fallback is the documented path, not a broken grid
/// source.
pub(crate) fn missing_compiler(error: &ShaderError) -> bool {
    error.message.starts_with(NO_COMPILER_NATIVE) || error.message.starts_with(NO_COMPILER_WEB)
}

/// The uniforms that place the pattern.
pub(crate) struct GridUniforms {
    /// The negated screen-space pattern origin, per axis.
    pub(crate) phase_x: AnimatedNode,
    pub(crate) phase_y: AnimatedNode,

    /// The screen distance between pattern points.
    pub(crate) spacing: AnimatedNode,

    /// The dot diameter, line thickness or cross thickness, in screen points.
    pub(crate) size: AnimatedNode,

    /// The cross arm half-length, in screen points; unused by other variants.
    pub(crate) arm: AnimatedNode,

    /// The dot ink.
    pub(crate) ink: Hsla,

    /// The fill behind the pattern; transparent when the app sets none.
    pub(crate) fill: Hsla,
}

/// What one grid frame needs from the pattern.
pub(crate) struct GridPattern {
    /// The variant.
    pub(crate) variant: BackgroundVariant,

    /// Flow points between origins.
    pub(crate) gap: f64,

    /// The mark size in flow points: dot diameter, line thickness, or cross
    /// arm length.
    pub(crate) size: f64,

    /// The pattern's flow-space shift.
    pub(crate) offset: (f64, f64),

    /// The dot ink.
    pub(crate) ink: Hsla,

    /// The fill behind the pattern.
    pub(crate) fill: Hsla,
}

/// A flow value as the shader's `f32`.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "shader uniforms are f32"
)]
fn scalar(value: f64) -> f32 {
    value as f32
}

impl GridPattern {
    /// The pattern's mode in the shader's `Uniforms`.
    fn mode(&self) -> f32 {
        match self.variant {
            BackgroundVariant::Dots => 0.0,
            BackgroundVariant::Lines => 1.0,
            BackgroundVariant::Cross => 2.0,
        }
    }

    /// The thickness in flow points, by the shared per-variant rule in
    /// [`variant_thickness`].
    fn thickness(&self) -> f64 {
        variant_thickness(self.variant, self.size)
    }
}

/// Builds the uniforms from the animated transform and the pattern.
///
/// `pan` is the total screen translation (the committed pan plus a live
/// gesture's), so the pattern moves with the graph natively. `zoom` is the
/// displayed (clamped) zoom, so a native overshoot past the limits never
/// shows in the grid.
pub(crate) fn grid_uniforms(
    pan: (&AnimatedNode, &AnimatedNode),
    zoom: &AnimatedNode,
    pattern: &GridPattern,
) -> GridUniforms {
    let (pan_x, pan_y) = pan;
    let (offset_x, offset_y) = pattern.offset;

    // screen = pan + zoom * flow, so the pattern origin sits at
    // `-(pan + zoom * offset)` and repeats every `gap * zoom` screen points.
    let phase_x = pan_x.add(&zoom.mul(scalar(offset_x))).mul(-1.0);
    let phase_y = pan_y.add(&zoom.mul(scalar(offset_y))).mul(-1.0);
    let arm = match pattern.variant {
        BackgroundVariant::Cross => pattern.size.max(1.0) * 0.5,
        _ => 0.0,
    };

    GridUniforms {
        phase_x,
        phase_y,
        spacing: zoom.mul(scalar(pattern.gap)),
        size: zoom.mul(scalar(pattern.thickness())),
        arm: zoom.mul(scalar(arm)),
        ink: pattern.ink,
        fill: pattern.fill,
    }
}

/// The mode number for `variant`, as a static uniform.
pub(crate) fn mode_of(pattern: &GridPattern) -> f32 {
    pattern.mode()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_source_compiles() {
        match Shader::compile(GRID_SOURCE) {
            Ok(_) => {}
            Err(error) if error.message.contains("no shader compiler") => {
                // No compiler in this build: the canvas fallback is the
                // expected path, so there is no WGSL to pin.
            }
            Err(error) => panic!(
                "the grid source is fixed: a break must fail here, not fall back to the canvas silently: {error}"
            ),
        }

        for uniform in [
            "phase_x", "phase_y", "spacing", "size", "arm", "mode", "ink", "fill",
        ] {
            assert!(
                GRID_SOURCE.contains(&format!("{uniform}:")),
                "grid uniform `{uniform}` is set on the layer but missing from `Uniforms`"
            );
        }
    }

    #[test]
    fn a_broken_grid_source_is_reported_not_swallowed() {
        let broken = "fn shade(uv: vec2f) -> vec4f {\n    return mystery_token;\n}\n";

        let Err(error) = compile_grid(broken) else {
            panic!("a source returning an undefined identifier must not compile");
        };

        assert!(
            !missing_compiler(&error),
            "this test needs the shader compiler (the dev-dependency enables nsh-core's `shader` feature): {error}"
        );

        let displayed = error.to_string();

        assert!(
            displayed.contains("mystery_token"),
            "the broken source diagnostic should name the offending token: {displayed}"
        );

        assert!(
            error.line > 0,
            "the broken source diagnostic should carry a non-zero line: {displayed}"
        );
    }

    #[test]
    fn missing_compiler_matches_both_sentinels_and_nothing_else() {
        let mut native = ShaderError::default();
        native.message =
            format!("{NO_COMPILER_NATIVE} (the NSH platform crate's feature `shader` is off)");

        assert!(
            missing_compiler(&native),
            "the native no-compiler sentinel should be recognised: {native}"
        );

        let mut web = ShaderError::default();
        web.message =
            format!("{NO_COMPILER_WEB} (it was linked for an app that imports no `Shader`)");

        assert!(
            missing_compiler(&web),
            "the web no-compiler sentinel should be recognised: {web}"
        );

        let mut real = ShaderError::default();
        real.message = "no definition found for `mystery_token`".to_string();
        real.line = 2;
        real.column = 12;

        assert!(
            !missing_compiler(&real),
            "a real diagnostic must not read as a missing compiler: {real}"
        );
    }
}
