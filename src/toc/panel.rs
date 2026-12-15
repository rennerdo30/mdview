//! TOC sidebar panel UI
//!
//! Refined, minimal table of contents with smooth interactions.

#![allow(dead_code)]

use std::borrow::Cow;

use egui::{Rounding, Ui, Vec2};

use super::{TocEntry, TocTree};
use crate::theme::style::{icon, radius, space, ThemeColors};

/// Height of a single TOC row.
const ROW_HEIGHT: f32 = 28.0;
/// Left padding of the first heading level.
const BASE_INDENT: f32 = space::LG;
/// Extra indent per heading level.
const INDENT_PER_LEVEL: f32 = space::MD;
/// Width of the accent bar marking the heading currently in view.
const ACTIVE_MARKER_WIDTH: f32 = 3.0;
/// Width of the keyboard focus outline.
const FOCUS_STROKE_WIDTH: f32 = 2.0;
/// Combined width reserved for the expand-all / collapse-all buttons.
const HEADER_BUTTON_WIDTH: f32 = 40.0;
/// Font size of the filter field.
const FILTER_FONT_SIZE: f32 = 12.0;
/// Font size per heading level (h1, h2, h3+).
const HEADING_FONT_SIZES: [f32; 3] = [13.0, 12.5, 12.0];
/// Size of the collapse/expand triangle.
const TOGGLE_TRIANGLE_SIZE: f32 = 9.0;
/// Hit area of the collapse/expand triangle.
const TOGGLE_HIT_SIZE: f32 = 16.0;
/// Distance from the heading text back to the centre of its triangle.
const TOGGLE_OFFSET: f32 = 14.0;
/// Smallest usable width for the filter field on very narrow sidebars.
const MIN_FILTER_WIDTH: f32 = 60.0;
/// Trailing padding reserved after the heading text.
const TEXT_TRAILING_PAD: f32 = space::LG;

/// Font size for a heading level (1-based).
fn heading_font_size(level: usize) -> f32 {
    let idx = level.saturating_sub(1).min(HEADING_FONT_SIZES.len() - 1);
    HEADING_FONT_SIZES[idx]
}

/// Paint the expand/collapse triangle. Drawn as a shape rather than a glyph so it renders
/// even when no loaded font covers the triangle code points.
fn paint_disclosure_triangle(ui: &Ui, center: egui::Pos2, collapsed: bool, color: egui::Color32) {
    let half = TOGGLE_TRIANGLE_SIZE / 2.0;
    let points = if collapsed {
        vec![
            egui::Pos2::new(center.x - half * 0.7, center.y - half),
            egui::Pos2::new(center.x + half * 0.8, center.y),
            egui::Pos2::new(center.x - half * 0.7, center.y + half),
        ]
    } else {
        vec![
            egui::Pos2::new(center.x - half, center.y - half * 0.7),
            egui::Pos2::new(center.x + half, center.y - half * 0.7),
            egui::Pos2::new(center.x, center.y + half * 0.8),
        ]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        color,
        egui::Stroke::NONE,
    ));
}

/// Paint the row background, the "currently in view" accent marker and the keyboard focus
/// ring, in that order. Order matters: egui paints shapes back to front, so the marker and
/// the focus ring have to be added *after* the background fill or they get covered up.
fn paint_row_states(
    ui: &Ui,
    rect: egui::Rect,
    colors: &ThemeColors,
    is_current: bool,
    is_focused: bool,
    is_hovered: bool,
) {
    let fill = if is_current {
        Some(colors.hover_bg)
    } else if is_focused || is_hovered {
        Some(colors.elevated_bg)
    } else {
        None
    };

    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, Rounding::ZERO, fill);
    }

    if is_current {
        let marker =
            egui::Rect::from_min_size(rect.min, Vec2::new(ACTIVE_MARKER_WIDTH, rect.height()));
        ui.painter()
            .rect_filled(marker, Rounding::ZERO, colors.accent);
    }

    if is_focused {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            egui::CornerRadius::same(radius::XS as u8),
            egui::Stroke::new(FOCUS_STROKE_WIDTH, colors.accent),
            egui::StrokeKind::Middle,
        );
    }
}

#[derive(Clone, Copy)]
struct VisibleRow {
    index: usize,
    depth: usize,
    has_children: bool,
}

/// Check if pre-lowercased heading text matches the search query.
/// Both `text_lower` and `query_lower` should already be lowercased.
fn matches_search(text_lower: &str, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    text_lower.contains(query_lower)
}

/// TOC panel widget
pub struct TocPanel {
    /// Collapsed state for each entry (by index)
    collapsed: Vec<bool>,

    /// Currently focused entry index for keyboard navigation
    focused_index: Option<usize>,

    /// Whether the TOC panel has keyboard focus
    has_focus: bool,

    /// Cached visible indices (invalidated when collapsed changes)
    cached_visible_indices: Option<Vec<usize>>,

    /// Search/filter query text
    search_query: String,

    /// Cached search query that matching_indices_cache was built for
    cached_search_query: String,

    /// Cached matching indices for search (invalidated when search_query changes)
    matching_indices_cache: Option<Vec<bool>>,

    /// Whether to request focus on the search field next frame
    request_search_focus: bool,
}

impl TocPanel {
    pub fn new() -> Self {
        Self {
            collapsed: Vec::new(),
            focused_index: None,
            has_focus: false,
            cached_visible_indices: None,
            search_query: String::new(),
            cached_search_query: String::new(),
            matching_indices_cache: None,
            request_search_focus: false,
        }
    }

    /// Render the TOC panel and return the index of clicked heading (if any)
    pub fn render(
        &mut self,
        ui: &mut Ui,
        toc: &TocTree,
        current_heading: Option<usize>,
        is_dark: bool,
    ) -> Option<usize> {
        // Ensure collapsed vector is sized correctly
        if self.collapsed.len() != toc.len() {
            self.collapsed.resize(toc.len(), false);
            self.cached_visible_indices = None; // Invalidate cache when TOC changes
        }

        // Pre-compute colors once per render (not per entry)
        let colors = ThemeColors::new(is_dark);

        if toc.is_empty() {
            ui.add_space(space::LG);
            ui.horizontal(|ui| {
                ui.add_space(space::LG);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("No headings")
                            .color(colors.text_muted)
                            .italics(),
                    );
                    ui.add_space(space::XXS);
                    ui.label(
                        egui::RichText::new("Headings in the document appear here.")
                            .color(colors.text_muted)
                            .small(),
                    );
                });
            });
            return None;
        }

        let mut clicked = None;

        // Render search input field with expand/collapse buttons
        ui.horizontal(|ui| {
            ui.add_space(space::SM);
            let field_width =
                (ui.available_width() - space::LG - HEADER_BUTTON_WIDTH).max(MIN_FILTER_WIDTH);
            let search_field = egui::TextEdit::singleline(&mut self.search_query)
                .hint_text("Filter headings")
                .desired_width(field_width)
                .font(egui::FontId::proportional(FILTER_FONT_SIZE))
                .margin(egui::Margin::symmetric(6, space::XS as i8));
            let response = ui
                .add(search_field)
                .on_hover_text("Filter the table of contents");

            if self.request_search_focus {
                response.request_focus();
                self.request_search_focus = false;
            }

            // If the search field has focus, don't let TOC panel steal keyboard events
            if response.has_focus() {
                self.has_focus = false;
            }

            // Expand/collapse all buttons
            let btn_color = colors.text_muted;
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(icon::PLUS)
                            .size(FILTER_FONT_SIZE)
                            .color(btn_color),
                    )
                    .frame(false),
                )
                .on_hover_text("Expand all headings")
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.expand_all();
            }
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(icon::MINUS)
                            .size(FILTER_FONT_SIZE)
                            .color(btn_color),
                    )
                    .frame(false),
                )
                .on_hover_text("Collapse all headings")
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.collapse_all();
            }
            ui.add_space(space::XS);
        });
        ui.add_space(space::XS);

        // Build set of matching entry indices for the current search query (cached)
        let matching_indices: Option<Vec<bool>> = if self.search_query.is_empty() {
            self.matching_indices_cache = None;
            self.cached_search_query.clear();
            None // No filtering
        } else {
            // Rebuild cache only when search query changes
            if self.cached_search_query != self.search_query
                || self.matching_indices_cache.is_none()
            {
                let query_lower = self.search_query.to_lowercase();
                let mut matches = vec![false; toc.len()];
                for entry in &toc.flat {
                    if matches_search(&entry.text_lower, &query_lower) {
                        matches[entry.index] = true;
                    }
                }
                self.matching_indices_cache = Some(matches);
                self.cached_search_query.clone_from(&self.search_query);
            }
            self.matching_indices_cache.clone()
        };

        // Build visible rows for virtualized rendering in the common no-filter case.
        let mut visible_rows: Option<Vec<VisibleRow>> = None;
        let visible_indices: Vec<usize> = if matching_indices.is_none() {
            let mut rows = Vec::new();
            self.collect_visible_rows(&toc.entries, 0, &mut rows);
            let indices = rows.iter().map(|row| row.index).collect();
            visible_rows = Some(rows);
            indices
        } else {
            // Ensure cache is populated, then take a clone for keyboard nav use
            self.ensure_visible_indices(toc);
            self.get_visible_indices_cached().to_vec()
        };

        // Handle keyboard navigation
        if self.has_focus {
            let nav_result = self.handle_keyboard_nav(ui, &visible_indices, toc.len());
            if nav_result.is_some() {
                clicked = nav_result;
            }
        }

        // Check for focus on the panel area
        let response = ui.interact(
            ui.available_rect_before_wrap(),
            ui.id().with("toc_focus"),
            egui::Sense::click(),
        );
        if response.clicked() {
            self.has_focus = true;
            if self.focused_index.is_none() && !visible_indices.is_empty() {
                self.focused_index = Some(visible_indices[0]);
            }
        }

        // Lose focus when clicking elsewhere
        if ui.input(|i| i.pointer.any_click()) && !response.hovered() {
            self.has_focus = false;
        }

        if let Some(rows) = visible_rows.as_ref() {
            // Virtualized list: render only visible TOC rows for smoother scrolling.
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, row_range| {
                    for row_idx in row_range {
                        let Some(row) = rows.get(row_idx) else {
                            continue;
                        };
                        let Some(entry) = toc.get(row.index) else {
                            continue;
                        };

                        if let Some(idx) = self.render_visible_row(
                            ui,
                            entry,
                            row.depth,
                            row.has_children,
                            current_heading,
                            self.focused_index,
                            &colors,
                        ) {
                            clicked = Some(idx);
                            self.focused_index = Some(idx);
                        }
                    }
                });
        } else {
            // Filter mode keeps the recursive renderer so descendants can stay visible
            // when only ancestors/children match the query.
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(space::XS);
                    for entry in &toc.entries {
                        if let Some(idx) = self.render_entry(
                            ui,
                            entry,
                            current_heading,
                            self.focused_index,
                            0,
                            &colors,
                            matching_indices.as_deref(),
                        ) {
                            clicked = Some(idx);
                            self.focused_index = Some(idx);
                        }
                    }
                    ui.add_space(space::LG);
                });
        }

        clicked
    }

    /// Ensure the visible indices cache is populated (call before accessing)
    fn ensure_visible_indices(&mut self, toc: &TocTree) {
        if self.cached_visible_indices.is_none() {
            let mut indices = Vec::new();
            self.collect_visible_indices(&toc.entries, &mut indices);
            self.cached_visible_indices = Some(indices);
        }
    }

    /// Get a flat list of visible (not collapsed) entry indices from cache
    fn get_visible_indices_cached(&self) -> &[usize] {
        self.cached_visible_indices.as_deref().unwrap_or(&[])
    }

    fn collect_visible_indices(&self, entries: &[TocEntry], indices: &mut Vec<usize>) {
        for entry in entries {
            indices.push(entry.index);
            let collapsed = self.collapsed.get(entry.index).copied().unwrap_or(false);
            if !collapsed && !entry.children.is_empty() {
                self.collect_visible_indices(&entry.children, indices);
            }
        }
    }

    fn collect_visible_rows(&self, entries: &[TocEntry], depth: usize, rows: &mut Vec<VisibleRow>) {
        for entry in entries {
            let has_children = !entry.children.is_empty();
            rows.push(VisibleRow {
                index: entry.index,
                depth,
                has_children,
            });

            let collapsed = self.collapsed.get(entry.index).copied().unwrap_or(false);
            if has_children && !collapsed {
                self.collect_visible_rows(&entry.children, depth + 1, rows);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_visible_row(
        &mut self,
        ui: &mut Ui,
        entry: &TocEntry,
        depth: usize,
        has_children: bool,
        current_heading: Option<usize>,
        focused_index: Option<usize>,
        colors: &ThemeColors,
    ) -> Option<usize> {
        let mut clicked = None;
        let indent = BASE_INDENT + (depth as f32 * INDENT_PER_LEVEL);
        let is_current = current_heading == Some(entry.index);
        let is_focused = focused_index == Some(entry.index);
        let mut collapsed = self.collapsed.get(entry.index).copied().unwrap_or(false);
        let item_height = ROW_HEIGHT;

        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), item_height),
            egui::Sense::click(),
        );
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

        let is_hovered = response.hovered();
        paint_row_states(ui, rect, colors, is_current, is_focused, is_hovered);

        if has_children {
            let toggle_pos = rect.min + Vec2::new(indent - TOGGLE_OFFSET, item_height / 2.0);
            let toggle_rect =
                egui::Rect::from_center_size(toggle_pos, Vec2::splat(TOGGLE_HIT_SIZE));
            let toggle_response = ui
                .interact(
                    toggle_rect,
                    ui.id().with(("toggle", entry.index)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);

            let toggle_color = if toggle_response.hovered() {
                colors.text_primary
            } else {
                colors.text_muted
            };

            paint_disclosure_triangle(ui, toggle_pos, collapsed, toggle_color);

            if toggle_response.clicked() {
                collapsed = !collapsed;
                if let Some(c) = self.collapsed.get_mut(entry.index) {
                    *c = collapsed;
                }
                self.cached_visible_indices = None;
            }
        }

        let text_color = if is_current {
            colors.accent
        } else if is_hovered {
            colors.text_primary
        } else {
            colors.text_secondary
        };

        let font_size = heading_font_size(entry.level);
        let max_text_width = rect.width() - indent - TEXT_TRAILING_PAD;
        let text = truncate_text(&entry.text, max_text_width, font_size);

        ui.painter().text(
            rect.min + Vec2::new(indent, item_height / 2.0),
            egui::Align2::LEFT_CENTER,
            &text,
            egui::FontId::proportional(font_size),
            text_color,
        );

        if response.clicked() {
            clicked = Some(entry.index);
        }

        if text != entry.text {
            response.on_hover_text(&entry.text);
        }

        clicked
    }

    /// Handle keyboard navigation, returns Some(index) if Enter was pressed on an entry
    fn handle_keyboard_nav(
        &mut self,
        ui: &mut Ui,
        visible_indices: &[usize],
        _toc_len: usize,
    ) -> Option<usize> {
        let mut result = None;

        ui.input(|i| {
            if i.key_pressed(egui::Key::ArrowDown) {
                if let Some(current) = self.focused_index {
                    if let Some(pos) = visible_indices.iter().position(|&x| x == current) {
                        if pos + 1 < visible_indices.len() {
                            self.focused_index = Some(visible_indices[pos + 1]);
                        }
                        // At last item: stay clamped (no-op)
                    } else if !visible_indices.is_empty() {
                        // Focused item not in visible list (e.g. collapsed), reset to first
                        self.focused_index = Some(visible_indices[0]);
                    }
                } else if !visible_indices.is_empty() {
                    self.focused_index = Some(visible_indices[0]);
                }
            }

            if i.key_pressed(egui::Key::ArrowUp) {
                if let Some(current) = self.focused_index {
                    if let Some(pos) = visible_indices.iter().position(|&x| x == current) {
                        if pos > 0 {
                            self.focused_index = Some(visible_indices[pos - 1]);
                        }
                        // At first item: stay clamped (no-op)
                    } else if !visible_indices.is_empty() {
                        // Focused item not in visible list, reset to last
                        self.focused_index = Some(visible_indices[visible_indices.len() - 1]);
                    }
                } else if !visible_indices.is_empty() {
                    self.focused_index = Some(visible_indices[visible_indices.len() - 1]);
                }
            }

            if i.key_pressed(egui::Key::ArrowRight) {
                // Expand current entry
                if let Some(current) = self.focused_index {
                    if let Some(c) = self.collapsed.get_mut(current) {
                        *c = false;
                    }
                }
            }

            if i.key_pressed(egui::Key::ArrowLeft) {
                // Collapse current entry
                if let Some(current) = self.focused_index {
                    if let Some(c) = self.collapsed.get_mut(current) {
                        *c = true;
                    }
                }
            }

            if i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space) {
                result = self.focused_index;
            }
        });

        result
    }

    /// Render a single TOC entry and its children recursively
    /// Uses pre-computed colors to avoid per-entry color lookups
    /// `matching_indices` is Some when filtering is active, None when no search is active
    #[allow(clippy::too_many_arguments)]
    fn render_entry(
        &mut self,
        ui: &mut Ui,
        entry: &TocEntry,
        current_heading: Option<usize>,
        focused_index: Option<usize>,
        depth: usize,
        colors: &ThemeColors,
        matching_indices: Option<&[bool]>,
    ) -> Option<usize> {
        // When filtering, check if this entry or any descendant matches
        let is_match = matching_indices
            .map(|m| m.get(entry.index).copied().unwrap_or(false))
            .unwrap_or(true);
        let has_matching_descendant = matching_indices
            .map(|m| self.has_matching_descendant(entry, m))
            .unwrap_or(false);

        // If filtering and neither this entry nor any descendant matches, hide it entirely
        if matching_indices.is_some() && !is_match && !has_matching_descendant {
            return None;
        }

        let mut clicked = None;
        let indent = BASE_INDENT + (depth as f32 * INDENT_PER_LEVEL);
        let is_current = current_heading == Some(entry.index);
        let is_focused = focused_index == Some(entry.index);
        let has_children = !entry.children.is_empty();
        // Look up collapsed state once (avoid 3 lookups per entry)
        let mut collapsed = self.collapsed.get(entry.index).copied().unwrap_or(false);

        // When filtering, force expand to show matching descendants
        if matching_indices.is_some() && has_matching_descendant {
            collapsed = false;
        }

        // Determine if this entry is dimmed (has a matching descendant but doesn't match itself)
        let is_dimmed = matching_indices.is_some() && !is_match;

        // Calculate item height
        let item_height = ROW_HEIGHT;

        // Allocate space for the item
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), item_height),
            egui::Sense::click(),
        );
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

        let is_hovered = response.hovered();
        paint_row_states(
            ui,
            rect,
            colors,
            is_current && !is_dimmed,
            is_focused,
            is_hovered,
        );

        // Collapse toggle for entries with children (uses cached collapsed value)
        if has_children {
            let toggle_pos = rect.min + Vec2::new(indent - TOGGLE_OFFSET, item_height / 2.0);
            let toggle_rect =
                egui::Rect::from_center_size(toggle_pos, Vec2::splat(TOGGLE_HIT_SIZE));

            let toggle_response = ui
                .interact(
                    toggle_rect,
                    ui.id().with(("toggle", entry.index)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);

            let toggle_color = if is_dimmed {
                colors.text_disabled
            } else if toggle_response.hovered() {
                colors.text_primary
            } else {
                colors.text_muted
            };

            paint_disclosure_triangle(ui, toggle_pos, collapsed, toggle_color);

            if toggle_response.clicked() {
                collapsed = !collapsed;
                if let Some(c) = self.collapsed.get_mut(entry.index) {
                    *c = collapsed;
                }
            }
        }

        // Entry text color - dimmed entries use disabled color
        let text_color = if is_dimmed {
            colors.text_disabled
        } else if is_current {
            colors.accent
        } else if is_hovered {
            colors.text_primary
        } else {
            colors.text_secondary
        };

        let font_size = heading_font_size(entry.level);

        // Truncate text if needed
        let max_text_width = rect.width() - indent - TEXT_TRAILING_PAD;
        let text = truncate_text(&entry.text, max_text_width, font_size);

        ui.painter().text(
            rect.min + Vec2::new(indent, item_height / 2.0),
            egui::Align2::LEFT_CENTER,
            &text,
            egui::FontId::proportional(font_size),
            text_color,
        );

        // Handle click
        if response.clicked() {
            clicked = Some(entry.index);
        }

        // Show full text on hover if truncated
        if text != entry.text {
            response.on_hover_text(&entry.text);
        }

        // Render children if not collapsed (uses cached collapsed value)
        if has_children && !collapsed {
            for child in &entry.children {
                if let Some(idx) = self.render_entry(
                    ui,
                    child,
                    current_heading,
                    focused_index,
                    depth + 1,
                    colors,
                    matching_indices,
                ) {
                    clicked = Some(idx);
                }
            }
        }

        clicked
    }

    /// Check if any descendant of this entry matches the search
    fn has_matching_descendant(&self, entry: &TocEntry, matches: &[bool]) -> bool {
        for child in &entry.children {
            if matches.get(child.index).copied().unwrap_or(false) {
                return true;
            }
            if self.has_matching_descendant(child, matches) {
                return true;
            }
        }
        false
    }

    /// Expand all entries
    pub fn expand_all(&mut self) {
        self.collapsed.fill(false);
        self.cached_visible_indices = None; // Invalidate cache
    }

    /// Collapse all entries
    pub fn collapse_all(&mut self) {
        self.collapsed.fill(true);
        self.cached_visible_indices = None; // Invalidate cache
    }

    /// Expand to show a specific heading by expanding all its ancestors
    pub fn expand_to(&mut self, toc: &TocTree, index: usize) {
        if index >= self.collapsed.len() {
            return;
        }

        // Find the path to this entry (all ancestor indices)
        let ancestors = self.find_ancestors(toc, index);

        // Expand all ancestors and the target itself
        for ancestor_idx in ancestors {
            if ancestor_idx < self.collapsed.len() {
                self.collapsed[ancestor_idx] = false;
            }
        }

        // Also expand the target entry
        self.collapsed[index] = false;

        // Invalidate cache since collapsed state changed
        self.cached_visible_indices = None;
    }

    /// Find all ancestor indices for a given entry index
    fn find_ancestors(&self, toc: &TocTree, target_index: usize) -> Vec<usize> {
        let mut ancestors = Vec::new();
        self.find_ancestors_recursive(&toc.entries, target_index, &mut ancestors);
        ancestors
    }

    /// Recursively search for ancestors
    fn find_ancestors_recursive(
        &self,
        entries: &[TocEntry],
        target_index: usize,
        path: &mut Vec<usize>,
    ) -> bool {
        for entry in entries {
            if entry.index == target_index {
                // Found the target
                return true;
            }

            if !entry.children.is_empty() {
                // Add this entry to the path and search children
                path.push(entry.index);
                if self.find_ancestors_recursive(&entry.children, target_index, path) {
                    return true;
                }
                // Not found in this subtree, remove from path
                path.pop();
            }
        }

        false
    }
}

/// Truncate text to fit within a given width
/// Returns Cow::Borrowed when no truncation needed (zero allocation)
fn truncate_text(text: &str, max_width: f32, font_size: f32) -> Cow<'_, str> {
    // Rough estimate: average character width for proportional fonts is about 0.55 * font_size
    let char_width = font_size * 0.55;
    let max_chars = (max_width / char_width) as usize;
    let char_count = text.chars().count();

    if char_count <= max_chars {
        Cow::Borrowed(text)
    } else if max_chars > 3 {
        let mut truncated = String::with_capacity(max_chars);
        truncated.extend(text.chars().take(max_chars - 3));
        truncated.push_str("...");
        Cow::Owned(truncated)
    } else {
        Cow::Borrowed(text)
    }
}

impl Default for TocPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl TocPanel {
    /// Set focus to the TOC panel
    pub fn focus(&mut self) {
        self.has_focus = true;
    }

    /// Remove focus from the TOC panel
    pub fn unfocus(&mut self) {
        self.has_focus = false;
    }

    /// Check if the TOC panel has focus
    pub fn is_focused(&self) -> bool {
        self.has_focus
    }

    /// Focus the search input field
    pub fn focus_search(&mut self) {
        self.request_search_focus = true;
    }

    /// Check if there is an active search query
    pub fn has_search(&self) -> bool {
        !self.search_query.is_empty()
    }

    /// Clear the search query
    pub fn clear_search(&mut self) {
        self.search_query.clear();
    }

    /// Get the current search query
    pub fn search_query(&self) -> &str {
        &self.search_query
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;

    #[test]
    fn test_toc_panel_new() {
        let panel = TocPanel::new();
        assert!(panel.collapsed.is_empty());
        assert!(panel.cached_visible_indices.is_none());
        assert!(panel.search_query.is_empty());
        assert!(!panel.request_search_focus);
    }

    #[test]
    fn test_truncate_text() {
        assert_eq!(truncate_text("short", 100.0, 14.0).as_ref(), "short");
        // Verify no allocation for short text
        assert!(matches!(
            truncate_text("short", 100.0, 14.0),
            Cow::Borrowed(_)
        ));
        // With font_size 14.0, char_width ~7.0, max_chars for 50.0 width is ~7 chars
        let result = truncate_text("this is a very long text", 50.0, 14.0);
        assert!(result.ends_with("..."));
        assert!(result.len() < "this is a very long text".len());
        // Verify truncated text is owned
        assert!(matches!(result, Cow::Owned(_)));
    }

    #[test]
    fn test_matches_search() {
        // matches_search expects both inputs to be pre-lowercased
        assert!(matches_search("hello world", "hello"));
        assert!(matches_search("hello world", "world"));
        assert!(matches_search("hello world", "lo wo"));
        assert!(matches_search("hello world", ""));
        assert!(!matches_search("hello world", "xyz"));
    }

    #[test]
    fn test_focus_search() {
        let mut panel = TocPanel::new();
        assert!(!panel.request_search_focus);
        panel.focus_search();
        assert!(panel.request_search_focus);
    }

    #[test]
    fn test_clear_search() {
        let mut panel = TocPanel::new();
        panel.search_query = "test query".to_string();
        panel.clear_search();
        assert!(panel.search_query.is_empty());
    }
}
