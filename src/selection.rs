//! SVG object selections preserve the original viewport, groups and definitions.
use crate::i18n::tr;
use resvg::usvg::roxmltree::{Document, Node};
use serde::Serialize;
use std::fmt;

#[derive(Debug)]
pub enum SelectionError {
    /// The drawing is no well-formed XML.
    Xml(resvg::usvg::roxmltree::Error),
    /// A selected object number is not in the drawing.
    ObjectMissing,
}

impl fmt::Display for SelectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(error) => write!(f, "{error}"),
            Self::ObjectMissing => f.write_str(tr("SVG-Objekt nicht vorhanden")),
        }
    }
}

impl std::error::Error for SelectionError {}

impl From<resvg::usvg::roxmltree::Error> for SelectionError {
    fn from(error: resvg::usvg::roxmltree::Error) -> Self {
        Self::Xml(error)
    }
}

impl From<SelectionError> for String {
    fn from(error: SelectionError) -> Self {
        error.to_string()
    }
}

#[derive(Serialize)]
pub struct Object {
    pub id: usize,
    pub label: String,
}

fn drawable(node: Node<'_, '_>) -> bool {
    matches!(
        node.tag_name().name(),
        "path"
            | "rect"
            | "circle"
            | "ellipse"
            | "line"
            | "polyline"
            | "polygon"
            | "text"
            | "image"
            | "use"
    )
}

fn selectable(node: Node<'_, '_>) -> bool {
    node.is_element()
        && drawable(node)
        && !node.ancestors().skip(1).any(|n| {
            drawable(n)
                || matches!(
                    n.tag_name().name(),
                    "defs" | "clipPath" | "mask" | "pattern" | "marker" | "symbol"
                )
        })
}

pub(crate) fn selectable_nodes<'a, 'i>(doc: &'a Document<'i>) -> Vec<Node<'a, 'i>> {
    doc.descendants().filter(|n| selectable(*n)).collect()
}

pub fn objects(svg: &str) -> Result<Vec<Object>, SelectionError> {
    if svg.is_empty() {
        return Ok(Vec::new());
    }
    let doc = Document::parse(svg)?;
    Ok(doc
        .descendants()
        .filter(|n| selectable(*n))
        .enumerate()
        .map(|(id, node)| {
            let name = node.attribute(("http://www.inkscape.org/namespaces/inkscape", "label"));
            let name = name
                .or_else(|| node.attribute("id"))
                .unwrap_or(node.tag_name().name());
            let paint = node
                .attribute("stroke")
                .filter(|p| *p != "none")
                .or_else(|| node.attribute("fill"))
                .unwrap_or(tr("geerbt"));
            Object {
                id,
                label: format!("{} · {} · {}", id + 1, name, paint),
            }
        })
        .collect())
}

/// The drawing with only the selected objects; the page keeps its size.
pub fn filter(svg: &str, selected: &[usize]) -> Result<String, SelectionError> {
    let doc = Document::parse(svg)?;
    let nodes: Vec<_> = doc.descendants().filter(|n| selectable(*n)).collect();
    if selected.iter().any(|id| *id >= nodes.len()) {
        return Err(SelectionError::ObjectMissing);
    }
    // Keep excluded objects inside defs so local <use> references still resolve.
    // The drawing order and ancestor transforms of selected objects stay intact.
    let mut result = svg.to_string();
    for (id, node) in nodes.iter().enumerate().rev() {
        if !selected.contains(&id) {
            let range = node.range();
            result.replace_range(
                range.clone(),
                &format!(
                    "<defs xmlns=\"http://www.w3.org/2000/svg\">{}</defs>",
                    &svg[range]
                ),
            );
        }
    }
    Ok(crate::svg::keep_size(result, svg))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excludes_definitions_and_keeps_references_and_transforms() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="60"><defs><path id="shape" d="M0 0L5 5"/></defs><g transform="translate(10 10)"><rect id="outline" width="20" height="20"/><use href="#shape"/><text>Hi</text></g></svg>"##;
        let list = objects(svg).unwrap();
        assert_eq!(list.len(), 3);
        assert!(list[0].label.contains("outline"));
        let filtered = filter(svg, &[1]).unwrap();
        assert_eq!(objects(&filtered).unwrap().len(), 1);
        assert!(filtered.contains("translate(10 10)"));
        assert!(filtered.contains("id=\"shape\""));
        assert!(filter(svg, &[3]).is_err());
    }
    #[test]
    fn a_drawing_without_a_size_keeps_its_page() {
        // usvg takes the bounds of the objects as the page here.
        for root in [
            "",
            r#" width="100%" height="100%""#,
            r#" width="200""#,
            r#" height="50%" viewBox="0 0 0 0""#,
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg"{root}><rect width="200" height="100"/><rect x="50" y="40" width="20" height="10"/></svg>"#
            );
            let filtered = filter(&svg, &[1]).unwrap();
            let all = crate::svg::content_fraction(&svg);
            assert_eq!(all, [0.0, 0.0, 1.0, 1.0], "{root}");
            let one = crate::svg::content_fraction(&filtered);
            assert!(
                one.iter()
                    .zip([0.25, 0.4, 0.35, 0.5])
                    .all(|(a, b)| (a - b).abs() < 1e-5),
                "{root}: {one:?}"
            );
            assert_eq!(filter(&filtered, &[0]).unwrap(), filtered);
        }
        // With a size of its own nothing is added.
        for root in [r#"width="200" height="100""#, r#"viewBox="0 0 200 100""#] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" {root}><rect width="20" height="10"/></svg>"#
            );
            assert_eq!(filter(&svg, &[0]).unwrap(), svg);
        }
    }
}
