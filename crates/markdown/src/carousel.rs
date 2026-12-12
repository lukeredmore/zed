use std::path::PathBuf;
use std::sync::Arc;

use gpui::{AnyElement, App, Entity, Image, ImageFormat, ImageSource, SharedUri, img};
use ui::prelude::*;

use crate::Markdown;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CarouselSlideContent {
    Image {
        url: String,
        alt: String,
        caption: Option<String>,
    },
    Code {
        language: String,
        code: String,
    },
    Svg {
        source: String,
    },
    Markdown {
        source: String,
    },
}

pub(crate) fn is_carousel_slide_separator(line: &str) -> bool {
    let trimmed = line.trim();
    let Some(rest) = trimmed.strip_prefix("<!--") else {
        return false;
    };
    let Some(inner) = rest.strip_suffix("-->") else {
        return false;
    };
    inner.trim().eq_ignore_ascii_case("slide")
}

pub(crate) fn split_carousel_slides(body: &str) -> Vec<String> {
    let mut slides: Vec<String> = Vec::new();
    let mut current_lines: Vec<&str> = Vec::new();
    let mut in_nested_fence = false;
    let mut nested_fence_char = b'`';
    let mut nested_fence_len = 0usize;

    for raw_line in body.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if !in_nested_fence {
            if is_carousel_slide_separator(line) {
                push_trimmed_slide(&mut slides, &mut current_lines);
                continue;
            }
            if let Some((fence_char, fence_len)) = parse_opening_fence(line) {
                in_nested_fence = true;
                nested_fence_char = fence_char;
                nested_fence_len = fence_len;
            }
            current_lines.push(line);
        } else {
            if is_closing_fence(line, nested_fence_char, nested_fence_len) {
                in_nested_fence = false;
            }
            current_lines.push(line);
        }
    }

    push_trimmed_slide(&mut slides, &mut current_lines);
    slides
}

pub(crate) fn parse_carousel_slide(slide: &str) -> CarouselSlideContent {
    let trimmed = slide.trim();
    if trimmed.is_empty() {
        return CarouselSlideContent::Markdown {
            source: String::new(),
        };
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    let non_empty: Vec<&str> = lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();

    if let Some(first) = non_empty.first()
        && non_empty.len() <= 2
        && let Some((url, alt)) = parse_single_image_line(first)
    {
        let caption = if let Some(second) = non_empty.get(1) {
            Some(strip_simple_caption_formatting(second))
        } else if !alt.is_empty() {
            Some(alt.clone())
        } else {
            None
        };
        return CarouselSlideContent::Image { url, alt, caption };
    }

    if let Some((language, code)) = parse_standalone_fenced_block(&lines) {
        let lower_lang = language.to_ascii_lowercase();
        if lower_lang == "svg" || (lower_lang == "xml" && code.trim_start().starts_with("<svg")) {
            return CarouselSlideContent::Svg { source: code };
        }
        return CarouselSlideContent::Code { language, code };
    }

    if trimmed.starts_with("<svg") && trimmed.contains("</svg>") {
        return CarouselSlideContent::Svg {
            source: trimmed.to_string(),
        };
    }

    CarouselSlideContent::Markdown {
        source: trimmed.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_carousel_card(
    block_start: usize,
    edit_offset: usize,
    slides: &[String],
    active_index: usize,
    markdown: Entity<Markdown>,
    can_edit_source: bool,
    image_resolver: Option<&dyn Fn(&str, &App) -> Option<ImageSource>>,
    cx: &App,
) -> AnyElement {
    let slide_count = slides.len();
    let clamped_index = active_index.min(slide_count.saturating_sub(1));
    let active_slide = slides
        .get(clamped_index)
        .map(|slide| parse_carousel_slide(slide))
        .unwrap_or(CarouselSlideContent::Markdown {
            source: String::new(),
        });

    let border_color = cx.theme().colors().border_variant;
    let bg_color = cx.theme().colors().surface_background;
    let muted_color = cx.theme().colors().text_muted;
    let accent_color = cx.theme().colors().text_accent;
    let code_bg = cx.theme().colors().element_background;

    let header_title = if slide_count > 1 {
        format!("CAROUSEL  {} / {}", clamped_index + 1, slide_count)
    } else {
        "CAROUSEL".to_string()
    };

    let mut header = h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .px_3()
        .py_1p5()
        .border_b_1()
        .border_color(border_color)
        .child(
            Label::new(header_title)
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        );

    if can_edit_source {
        let edit_markdown = markdown.clone();
        header = header.child(
            Button::new(("carousel-edit", block_start), "Source")
                .label_size(LabelSize::XSmall)
                .style(ButtonStyle::Subtle)
                .on_click(move |_, window, cx| {
                    let focus_handle = edit_markdown.update(cx, |md, cx| {
                        md.set_selection_range(edit_offset..edit_offset, cx);
                        md.focus_handle.clone()
                    });
                    window.focus(&focus_handle, cx);
                }),
        );
    }

    let body_el: AnyElement = match active_slide {
        CarouselSlideContent::Image { url, alt, caption } => {
            let resolved_source = image_resolver
                .and_then(|resolve| resolve(&url, cx))
                .or_else(|| resolve_fallback_image_source(&url));

            let mut container = v_flex().w_full().items_center();
            if let Some(source) = resolved_source {
                container = container.child(
                    img(source)
                        .id(("carousel-slide-img", block_start * 1009 + clamped_index))
                        .min_w_0()
                        .w_full()
                        .max_h(px(460.)),
                );
            } else {
                let fallback_label = if alt.is_empty() { url } else { alt };
                container = container.child(
                    div()
                        .p_4()
                        .text_sm()
                        .text_color(muted_color)
                        .child(fallback_label),
                );
            }
            if let Some(caption_text) = caption.filter(|text| !text.is_empty()) {
                container = container.child(
                    div().px_3().py_1p5().child(
                        Label::new(caption_text)
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                    ),
                );
            }
            container.into_any_element()
        }
        CarouselSlideContent::Svg { source } => {
            if let Some((normalized_svg, _, _)) = crate::folio_dylib::normalize_svg_markup(&source)
            {
                let svg_image = Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    normalized_svg.into_bytes(),
                ));
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        img(ImageSource::Image(svg_image))
                            .id(("carousel-slide-svg", block_start * 1009 + clamped_index))
                            .min_w_0()
                            .max_w_full()
                            .max_h(px(460.)),
                    )
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .p_3()
                    .rounded_sm()
                    .bg(code_bg)
                    .text_sm()
                    .child(source)
                    .into_any_element()
            }
        }
        CarouselSlideContent::Code { language, code } => v_flex()
            .w_full()
            .p_3()
            .gap_1p5()
            .rounded_sm()
            .bg(code_bg)
            .when(!language.is_empty(), |this| {
                this.child(
                    div().w_full().flex().justify_end().child(
                        Label::new(language.to_ascii_uppercase())
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    ),
                )
            })
            .child(div().w_full().text_sm().child(code))
            .into_any_element(),
        CarouselSlideContent::Markdown { source } => {
            let mut column = v_flex().w_full().p_3().gap_1();
            for line in source.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(heading_text) = strip_heading_prefix(trimmed) {
                    column = column.child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(heading_text.to_string()),
                    );
                } else if let Some(bullet) = trimmed
                    .strip_prefix("- ")
                    .or_else(|| trimmed.strip_prefix("* "))
                {
                    column = column.child(div().text_sm().pl_2().child(format!("• {}", bullet)));
                } else {
                    column = column.child(div().text_sm().child(line.to_string()));
                }
            }
            column.into_any_element()
        }
    };

    let mut card = v_flex()
        .id(("markdown-carousel-card", block_start))
        .w_full()
        .my_2()
        .rounded_md()
        .border_1()
        .border_color(border_color)
        .bg(bg_color)
        .overflow_hidden()
        .child(header)
        .child(div().w_full().child(body_el));

    if slide_count > 1 {
        let prev_markdown = markdown.clone();
        let next_markdown = markdown.clone();
        let prev_index = (clamped_index + slide_count - 1) % slide_count;
        let next_index = (clamped_index + 1) % slide_count;

        let mut dots = h_flex().items_center().gap_1p5();
        if slide_count <= 12 {
            for idx in 0..slide_count {
                let dot_markdown = markdown.clone();
                let is_active = idx == clamped_index;
                dots = dots.child(
                    div()
                        .id(("carousel-dot", block_start * 1009 + idx))
                        .size(px(8.))
                        .rounded_full()
                        .cursor_pointer()
                        .bg(if is_active {
                            accent_color
                        } else {
                            muted_color.opacity(0.35)
                        })
                        .on_click(move |_, _, cx| {
                            dot_markdown.update(cx, |md, cx| {
                                md.set_carousel_active_slide(block_start, idx, slide_count, cx);
                            });
                        }),
                );
            }
        } else {
            dots = dots.child(
                Label::new(format!("Slide {} of {}", clamped_index + 1, slide_count))
                    .size(LabelSize::XSmall)
                    .color(Color::Muted),
            );
        }

        let footer = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .px_3()
            .py_1p5()
            .border_t_1()
            .border_color(border_color)
            .child(
                Button::new(("carousel-prev", block_start), "‹ Prev")
                    .label_size(LabelSize::XSmall)
                    .style(ButtonStyle::Subtle)
                    .on_click(move |_, _, cx| {
                        prev_markdown.update(cx, |md, cx| {
                            md.set_carousel_active_slide(block_start, prev_index, slide_count, cx);
                        });
                    }),
            )
            .child(dots)
            .child(
                Button::new(("carousel-next", block_start), "Next ›")
                    .label_size(LabelSize::XSmall)
                    .style(ButtonStyle::Subtle)
                    .on_click(move |_, _, cx| {
                        next_markdown.update(cx, |md, cx| {
                            md.set_carousel_active_slide(block_start, next_index, slide_count, cx);
                        });
                    }),
            );

        card = card.child(footer);
    }

    card.into_any_element()
}

fn resolve_fallback_image_source(url: &str) -> Option<ImageSource> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(ImageSource::from(SharedUri::from(trimmed.to_string())));
    }
    let path_str = trimmed.strip_prefix("file://").unwrap_or(trimmed);
    let path = PathBuf::from(path_str);
    if path.is_absolute() && path.exists() {
        return Some(ImageSource::from(path));
    }
    None
}

fn push_trimmed_slide(slides: &mut Vec<String>, current_lines: &mut Vec<&str>) {
    let start = current_lines
        .iter()
        .position(|line| !line.trim().is_empty());
    let end = current_lines
        .iter()
        .rposition(|line| !line.trim().is_empty());
    if let (Some(first), Some(last)) = (start, end)
        && let Some(slice) = current_lines.get(first..=last)
    {
        slides.push(slice.join("\n"));
    }
    current_lines.clear();
}

fn parse_opening_fence(line: &str) -> Option<(u8, usize)> {
    let bytes = line.as_bytes();
    let leading_spaces = bytes.iter().take_while(|byte| **byte == b' ').count();
    if leading_spaces > 3 {
        return None;
    }
    let rest = line.get(leading_spaces..)?;
    let first = *rest.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let fence_len = rest
        .as_bytes()
        .iter()
        .take_while(|byte| **byte == first)
        .count();
    if fence_len < 3 {
        return None;
    }
    let info = rest.get(fence_len..).unwrap_or("");
    if first == b'`' && info.contains('`') {
        return None;
    }
    Some((first, fence_len))
}

fn is_closing_fence(line: &str, fence_char: u8, min_len: usize) -> bool {
    let leading_spaces = line
        .as_bytes()
        .iter()
        .take_while(|byte| **byte == b' ')
        .count();
    if leading_spaces > 3 {
        return false;
    }
    let Some(rest) = line.get(leading_spaces..) else {
        return false;
    };
    let fence_len = rest
        .as_bytes()
        .iter()
        .take_while(|byte| **byte == fence_char)
        .count();
    if fence_len < min_len {
        return false;
    }
    rest.get(fence_len..)
        .is_some_and(|tail| tail.trim().is_empty())
}

fn parse_single_image_line(line: &str) -> Option<(String, String)> {
    if let Some(after_bang) = line.strip_prefix("![")
        && let Some(close_bracket) = after_bang.find("](")
        && line.ends_with(')')
    {
        let alt = after_bang.get(..close_bracket)?.trim().to_string();
        let inner = after_bang
            .get(close_bracket + 2..after_bang.len().saturating_sub(1))?
            .trim();
        let url = if let Some(after_lt) = inner.strip_prefix('<') {
            let close_gt = after_lt.find('>')?;
            after_lt.get(..close_gt)?.trim().to_string()
        } else {
            inner.split_whitespace().next()?.to_string()
        };
        if !url.is_empty() {
            return Some((url, alt));
        }
    }
    None
}

fn strip_simple_caption_formatting(line: &str) -> String {
    let trimmed = line.trim();
    if ((trimmed.starts_with('*') && trimmed.ends_with('*') && !trimmed.starts_with("**"))
        || (trimmed.starts_with('_') && trimmed.ends_with('_') && !trimmed.starts_with("__")))
        && trimmed.len() >= 2
    {
        return trimmed[1..trimmed.len() - 1].to_string();
    }
    trimmed.to_string()
}

fn parse_standalone_fenced_block(lines: &[&str]) -> Option<(String, String)> {
    if lines.len() < 2 {
        return None;
    }
    let first = *lines.first()?;
    let last = *lines.last()?;
    let (fence_char, fence_len) = parse_opening_fence(first)?;
    if !is_closing_fence(last, fence_char, fence_len) {
        return None;
    }
    let middle = lines.get(1..lines.len().saturating_sub(1))?;
    if middle
        .iter()
        .any(|line| is_closing_fence(line, fence_char, fence_len))
    {
        return None;
    }
    let leading_spaces = first
        .as_bytes()
        .iter()
        .take_while(|byte| **byte == b' ')
        .count();
    let info = first.get(leading_spaces + fence_len..).unwrap_or("").trim();
    let language = info.split_whitespace().next().unwrap_or("").to_string();
    Some((language, middle.join("\n")))
}

fn strip_heading_prefix(trimmed: &str) -> Option<&str> {
    let hashes = trimmed.bytes().take_while(|byte| *byte == b'#').count();
    if (1..=6).contains(&hashes) {
        trimmed.get(hashes..)?.strip_prefix(' ')
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_slides_and_preserves_nested_code_fences() {
        let body = "\
![Before](/tmp/before.jpg)
<!-- slide -->
```python
# <!-- slide -->
def example():
    return 1
```
<!--  SLIDE  -->
![After](/tmp/after.jpg)";

        let slides = split_carousel_slides(body);
        assert_eq!(slides.len(), 3);
        assert_eq!(slides[0], "![Before](/tmp/before.jpg)");
        assert!(slides[1].contains("# <!-- slide -->"));
        assert_eq!(slides[2], "![After](/tmp/after.jpg)");
    }

    #[test]
    fn parses_image_code_and_markdown_slides() {
        assert_eq!(
            parse_carousel_slide("![Before — Live Prod](/tmp/before.jpg)"),
            CarouselSlideContent::Image {
                url: "/tmp/before.jpg".to_string(),
                alt: "Before — Live Prod".to_string(),
                caption: Some("Before — Live Prod".to_string()),
            }
        );
        assert_eq!(
            parse_carousel_slide("```rust\nfn main() {}\n```"),
            CarouselSlideContent::Code {
                language: "rust".to_string(),
                code: "fn main() {}".to_string(),
            }
        );
    }
}
