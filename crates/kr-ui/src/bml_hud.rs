//! `.bml` HUD layout parser (`stage/*/stage_window.bml`) & `800x600 -> 1920x1080` layout projection.

use std::collections::HashMap;

use kr_game::GameMode;
use kr_rho::{BinXmlNode, Vfs};

#[derive(Debug, Clone, Copy)]
pub struct VirtualRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl VirtualRect {
    pub fn parse(s: &str) -> Option<Self> {
        let mut nums = s.split_whitespace().filter_map(|t| t.parse::<f32>().ok());
        Some(Self {
            x0: nums.next()?,
            y0: nums.next()?,
            x1: nums.next()?,
            y1: nums.next()?,
        })
    }

    pub fn w(self) -> f32 {
        (self.x1 - self.x0).max(0.0)
    }

    pub fn h(self) -> f32 {
        (self.y1 - self.y0).max(0.0)
    }

    pub fn translate(self, dx: f32, dy: f32) -> Self {
        Self {
            x0: self.x0 + dx,
            y0: self.y0 + dy,
            x1: self.x1 + dx,
            y1: self.y1 + dy,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorEdge {
    Left,
    Center,
    Right,
}

/// Map a virtual `800x600` rectangle onto `vw x vh` (`1920x1080` default) preserving 1:1 widget aspect ratio.
pub fn project_rect(r: VirtualRect, anchor: AnchorEdge, vw: f32, vh: f32) -> [f32; 4] {
    let scale = (vh / 600.0).max(0.1);
    let w = r.w() * scale;
    let h = r.h() * scale;
    let y = r.y0 * scale;
    let x = match anchor {
        AnchorEdge::Left => r.x0 * scale,
        AnchorEdge::Center => vw * 0.5 + (r.x0 - 400.0) * scale,
        AnchorEdge::Right => vw - (800.0 - r.x0) * scale,
    };
    [x, y, w, h]
}

#[derive(Debug, Clone)]
pub struct HudWidget {
    pub name: String,
    pub tag: String,
    pub rect: VirtualRect,
    pub uv_rect: Option<VirtualRect>,
    pub texture: Option<String>,
    pub font_size: Option<[f32; 2]>,
    pub font_pos: Option<[f32; 2]>,
    pub font_str: Option<String>,
    pub min_degree: f32,
    pub max_degree: f32,
    pub min_value: f32,
    pub max_value: f32,
    pub axis: [f32; 2],
    pub visible: bool,
    pub anchor: AnchorEdge,
}

#[derive(Debug, Clone)]
pub struct ParsedHud {
    pub mode: GameMode,
    pub widgets: Vec<HudWidget>,
    by_name: HashMap<String, usize>,
}

impl ParsedHud {
    pub fn load_for_mode(vfs: &Vfs, mode: GameMode) -> Self {
        let path = match mode {
            GameMode::TimeAttack => "KartRider/stage/timeAttack/stage_window.bml",
            GameMode::SpeedIndi => "KartRider/stage/speedIndiGame/stage_window.bml",
            GameMode::ItemIndi => "KartRider/stage/itemIndiGame/stage_window.bml",
            GameMode::SpeedTeam => "KartRider/stage/speedTeamGame/stage_window.bml",
            GameMode::ItemTeam => "KartRider/stage/itemTeamGame/stage_window.bml",
        };
        let node = vfs
            .read_bml(path)
            .or_else(|_| vfs.read_bml("KartRider/stage/speedIndiGame/stage_window.bml"))
            .expect("stage_window.bml");

        let mut widgets = Vec::new();
        collect_widgets(&node, 0.0, 0.0, AnchorEdge::Left, false, &mut widgets);
        let mut by_name = HashMap::new();
        for (i, w) in widgets.iter().enumerate() {
            if !w.name.is_empty() {
                by_name.entry(w.name.to_ascii_lowercase()).or_insert(i);
            }
        }
        Self {
            mode,
            widgets,
            by_name,
        }
    }

    pub fn widget(&self, name: &str) -> Option<&HudWidget> {
        self.by_name
            .get(&name.to_ascii_lowercase())
            .and_then(|&i| self.widgets.get(i))
    }
}

fn parse_pair(s: Option<&str>) -> Option<[f32; 2]> {
    let mut it = s?.split_whitespace().filter_map(|t| t.parse::<f32>().ok());
    Some([it.next()?, it.next()?])
}

fn classify_anchor(rect: VirtualRect, parent_anchor: AnchorEdge, has_parent_anchor: bool) -> AnchorEdge {
    if has_parent_anchor {
        return parent_anchor;
    }
    let mid = 0.5 * (rect.x0 + rect.x1);
    if mid >= 520.0 {
        AnchorEdge::Right
    } else if mid <= 280.0 {
        AnchorEdge::Left
    } else {
        AnchorEdge::Center
    }
}

fn collect_widgets(
    node: &BinXmlNode,
    parent_x: f32,
    parent_y: f32,
    parent_anchor: AnchorEdge,
    has_parent_anchor: bool,
    out: &mut Vec<HudWidget>,
) {
    let local = node
        .attr("clientRect")
        .and_then(VirtualRect::parse)
        .unwrap_or(VirtualRect {
            x0: 0.0,
            y0: 0.0,
            x1: 800.0,
            y1: 600.0,
        });
    let abs = local.translate(parent_x, parent_y);
    let name = node.attr("name").unwrap_or("").to_string();
    let visible = node
        .attr("visible")
        .map(|v| !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);

    // Top-level HUD groups inside `800x600` pick edge anchoring so 16:9 stays crisp without horizontal warp.
    let is_root = abs.w() >= 799.0 && abs.h() >= 599.0;
    let anchor = if is_root {
        AnchorEdge::Left
    } else {
        classify_anchor(abs, parent_anchor, has_parent_anchor)
    };
    let next_has_anchor = has_parent_anchor || (!is_root && (abs.x0 > 1.0 || abs.x1 < 799.0));

    if !is_root {
        out.push(HudWidget {
            name,
            tag: node.tag.clone(),
            rect: abs,
            uv_rect: node.attr("uvRect").and_then(VirtualRect::parse),
            texture: node.attr("texture").map(ToString::to_string),
            font_size: parse_pair(node.attr("fontSize")),
            font_pos: parse_pair(node.attr("fontPos")),
            font_str: node.attr("fontStr").map(ToString::to_string),
            min_degree: node
                .attr("minDegree")
                .and_then(|s| s.parse().ok())
                .unwrap_or(-90.0),
            max_degree: node
                .attr("maxDegree")
                .and_then(|s| s.parse().ok())
                .unwrap_or(180.0),
            min_value: node
                .attr("minValue")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
            max_value: node
                .attr("maxValue")
                .and_then(|s| s.parse().ok())
                .unwrap_or(360.0),
            axis: parse_pair(node.attr("axis")).unwrap_or([0.0, 0.0]),
            visible,
            anchor,
        });
    }

    for child in &node.children {
        collect_widgets(child, abs.x0, abs.y0, anchor, next_has_anchor, out);
    }
}
