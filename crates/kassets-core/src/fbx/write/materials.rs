//! The materials: a Phong, whose values are those that Blender writes and reads, and beside them
//! what a Phong has no place for, in properties of Kassets.

use super::pictures::Dressed;
use super::records::{Record, record};
use super::{WriteError, named, properties};
use crate::fbx::material::{CUTOFF, DOUBLE_SIDED, OCCLUSION, TRANSMISSION, TRANSPARENCY};
use crate::glb::materials::called;
use crate::model::Transparency;

/// What a `Material` holds. What another tool does not see is said in `lost`.
pub(super) fn object(
    dressed: &Dressed,
    number: i64,
    lost: &mut Vec<String>,
) -> Result<Record, WriteError> {
    let material = &dressed.material;
    let called = called(material);
    let mut only_ours = |what: &str| {
        lost.push(format!("only Kassets reads in an FBX that {called} {what}"));
    };

    // A colour goes up to 1, the light that is given off may be stronger.
    let strength = material.emissive.max_element().max(1.0);
    let base = material.base_color.as_dvec3().to_array();
    let gloss = (1.0 - f64::from(material.roughness)) * 10.0;
    let through = 1.0 - f64::from(material.opacity);
    let mut held = vec![
        colour("DiffuseColor", base),
        number_of("DiffuseFactor", 1.0),
        colour(
            "EmissiveColor",
            (material.emissive.as_dvec3() / f64::from(strength)).to_array(),
        ),
        number_of("EmissiveFactor", strength.into()),
        colour("AmbientColor", [0.0; 3]),
        number_of("AmbientFactor", 0.0),
        // Some tools take the factor, others the colour when the factor is 0 or 1.
        colour(
            "TransparentColor",
            [if through > 0.0 { 1.0 } else { 0.0 }; 3],
        ),
        number_of("TransparencyFactor", through),
        number_of("Opacity", material.opacity.into()),
        colour("SpecularColor", base),
        number_of("SpecularFactor", 0.25),
        number_of("Shininess", gloss * gloss),
        number_of("ShininessExponent", gloss * gloss),
        colour("ReflectionColor", base),
        number_of("ReflectionFactor", material.metallic.into()),
    ];

    let transparency = match material.transparency {
        Transparency::Opaque => "opaque",
        Transparency::Cutout(cutoff) => {
            only_ours("is cut out");
            held.push(ours(CUTOFF, "double", "Number").value(f64::from(cutoff)));
            "cutout"
        }
        Transparency::Blend => "blend",
    };
    let wears = |property: &str| dressed.worn.iter().any(|it| it.property == property);
    if wears("NormalMap") {
        let strength = f64::from(material.normal_scale);
        held.push(head("BumpFactor", "double", "Number", "").value(strength));
    }
    if wears(OCCLUSION) {
        let strength = f64::from(material.occlusion_strength);
        held.push(ours(OCCLUSION, "double", "Number").value(strength));
    }
    held.push(ours(TRANSPARENCY, "KString", "").value(transparency));
    if material.transmission > 0.0 {
        only_ours("lets light through");
        let share = f64::from(material.transmission);
        held.push(ours(TRANSMISSION, "double", "Number").value(share));
    }
    if material.double_sided {
        only_ours("is seen from both sides");
    }
    held.push(ours(DOUBLE_SIDED, "bool", "").value(i32::from(material.double_sided)));

    Ok(named("Material", number, &material.name, "")?.holds([
        record("Version").value(102),
        record("ShadingModel").value("Phong"),
        record("MultiLayer").value(0),
        properties(held),
    ]))
}

fn colour(name: &str, value: [f64; 3]) -> Record {
    value
        .into_iter()
        .fold(head(name, "Color", "", "A"), Record::value)
}

fn number_of(name: &str, value: f64) -> Record {
    head(name, "Number", "", "A").value(value)
}

/// One that the user added, for the other tools: they show it or leave it.
fn ours(name: &str, kind: &str, label: &str) -> Record {
    head(name, kind, label, "U")
}

fn head(name: &str, kind: &str, label: &str, flags: &str) -> Record {
    [name, kind, label, flags]
        .into_iter()
        .fold(record("P"), Record::value)
}
