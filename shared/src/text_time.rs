//! Detect animated text spacing and variable-font axis properties.
//!
//! Detects ExoAlight text timing from the compatible scene XML format.

use crate::legacy_xml::{XmlError, XmlNode};

pub const FONT_WEIGHT_EFFECT: &str = "absent.fontweight";
pub const TEXT_SPACING_EFFECT: &str = "absent.textspacing";
pub const FOREIGN_TEXT_SPACING_EFFECT: &str = "com.alightcreative.effects.textspacing";
pub const FONT_AXIS_PREFIX: &str = "fontAxis.";

pub fn animates_text_spacing_xml(xml: &str) -> Result<bool, XmlError> {
    Ok(animates_text_spacing(&XmlNode::parse(xml)?))
}

pub fn animates_text_spacing(node: &XmlNode) -> bool {
    if node.name == "effect"
        && node.attr("id").is_some_and(|id| {
            matches!(
                id,
                FONT_WEIGHT_EFFECT | TEXT_SPACING_EFFECT | FOREIGN_TEXT_SPACING_EFFECT
            )
        })
        && node
            .children
            .iter()
            .any(|parameter| parameter.children.iter().any(|child| child.name == "kf"))
    {
        return true;
    }

    if node.name == "property"
        && node
            .attr("name")
            .is_some_and(|name| name.starts_with(FONT_AXIS_PREFIX))
        && node.children.iter().any(|child| child.name == "kf")
    {
        return true;
    }

    node.children.iter().any(animates_text_spacing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_timed_text_effect_parameters() {
        for effect_id in [
            FONT_WEIGHT_EFFECT,
            TEXT_SPACING_EFFECT,
            FOREIGN_TEXT_SPACING_EFFECT,
        ] {
            let xml = format!(
                "<scene><effect id=\"{effect_id}\"><parameter><kf time=\"0\"/></parameter></effect></scene>"
            );
            assert!(animates_text_spacing_xml(&xml).unwrap(), "{effect_id}");
        }
    }

    #[test]
    fn requires_keyframes_directly_under_parameter_or_property() {
        assert!(!animates_text_spacing_xml(
            "<effect id=\"absent.textspacing\"><parameter value=\"1\"/></effect>"
        )
        .unwrap());
        assert!(!animates_text_spacing_xml(
            "<effect id=\"other\"><parameter><kf/></parameter></effect>"
        )
        .unwrap());
        assert!(!animates_text_spacing_xml(
            "<effect id=\"absent.textspacing\"><parameter><group><kf/></group></parameter></effect>"
        )
        .unwrap());
    }

    #[test]
    fn detects_animated_font_axis_and_recurses() {
        assert!(animates_text_spacing_xml(
            "<scene><layer><property name=\"fontAxis.wght\"><kf/></property></layer></scene>"
        )
        .unwrap());
        assert!(!animates_text_spacing_xml("<property name=\"color\"><kf/></property>").unwrap());
    }

    #[test]
    fn reports_malformed_xml_to_the_caller() {
        assert!(animates_text_spacing_xml("<scene>").is_err());
    }
}
