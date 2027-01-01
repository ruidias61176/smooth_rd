//! The quick note: one sheet of paper that is always there and saves itself.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::{Align, Shared};
use smooth_core::i18n::{plural, tr};
use smooth_core::note::{first, wrap};
use smooth_core::rect;

const W: f32 = 430.0;
const PAD: f32 = 18.0;
pub const LINE: f32 = 22.0;
pub const SIZE: f32 = 14.5;
/// So many lines are always there, and never more than so many.
const LEAST: usize = 7;
const MOST: usize = 18;
/// How wide the text is, inside its sheet.
pub const TEXT: f32 = W - 2.0 * PAD - 28.0;

pub fn lines(sh: &Shared, text: &str) -> Vec<(usize, usize)> {
    wrap(text, |s| sh.measure(s.trim_end(), SIZE, 400, None).0 <= TEXT)
}
/// How many fit on this screen.
pub fn room(ctx: Ctx) -> usize {
    MOST.min(((ctx.h - 260.0) / LINE).max(3.0) as usize)
}
fn shown(n: usize, ctx: Ctx) -> usize {
    n.clamp(LEAST.min(room(ctx)), room(ctx))
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let n = shown(lines(sh, st.draft(Field::Note)).len(), ctx);
    (W, PAD * 2.0 + 40.0 + n as f32 * LINE + 24.0 + 34.0)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(40.0);
    ui.icon_button(head.cut_right(32.0).center(30.0, 30.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::EDIT, head.cut_left(22.0), 15.0, c.accent);
    head.cut_left(6.0);
    ui.text(tr("Note"), head, 16.0, 600, c.text);
    let mut foot = a.cut_bottom(34.0);
    foot.cut_top(8.0);
    let text = st.draft(Field::Note).to_string();
    let all = lines(ui.p.shared(), &text);
    let empty = Default::default();
    let t = st.drafts.get(&Field::Note).unwrap_or(&empty);
    let words = text.split_whitespace().count();
    ui.text(&plural(words as u64, "word", "words", ["słowo", "słowa", "słów"]), foot, 12.0, 400, c.faint);
    ui.right(tr("Saves itself"), foot, 12.0, 400, c.faint);

    ui.p.fill(a, 14.0, c.well);
    let s = ui.spot(a, tr("Note"), 14.0, Act::Field(Field::Note));
    s.role = Role::Field;
    s.glow = None;
    let n = shown(all.len(), ui.ctx);
    let sheet = rect(a.x + 14.0, a.y + 12.0, TEXT, n as f32 * LINE);
    ui.out.edits.push((Field::Note, sheet, SIZE));
    if text.is_empty() {
        ui.text(tr("Write something you must not forget…"), rect(sheet.x, sheet.y, sheet.w, LINE), SIZE, 400, c.faint);
    }
    let from = first(&all, t.caret, n);
    let on = st.field == Some(Field::Note);
    let marked = t.selection();
    for (i, (l, r)) in all.iter().enumerate().skip(from).take(n) {
        let y = sheet.y + (i - from) as f32 * LINE;
        let x = |at: usize| ui.p.measure(&text.chars().skip(*l).take(at - l).collect::<String>(), SIZE, 400);
        if on && marked.0 < marked.1 && marked.0 <= *r && marked.1 > *l {
            let (x0, x1) = (x(marked.0.max(*l)), x(marked.1.min(*r)));
            // A break that is part of it shows as a little more.
            let more = if marked.1 > *r { 6.0 } else { 0.0 };
            ui.p.fill(rect(sheet.x + x0, y + 1.0, x1 - x0 + more, LINE - 2.0), 4.0, c.accent.alpha(0.35));
        }
        let s: String = text.chars().skip(*l).take(r - l).collect();
        ui.p.text(&s, rect(sheet.x, y, sheet.w + 40.0, LINE), Ui::style(SIZE, 400, c.text, Align::Left));
        if on && smooth_core::note::line_of(&all, t.caret) == i {
            ui.out.caret = Some(rect(sheet.x + x(t.caret.min(*r)), y + 3.0, 1.6, LINE - 6.0));
        }
    }
}
