use super::*;

#[test]
fn short_code_blocks_and_paragraphs_are_kept_whole() {
    let mut card = Card::new("T".into());
    card.description = format!(
        "{}\n\n```\n{}\n```\n\n{}",
        lines("filler", 38),
        lines("code", 8),
        lines("para", 6)
    );
    let pages = laid_out(&card);
    assert_eq!(page_of(&pages, "code 0"), page_of(&pages, "code 7"));
    assert_eq!(page_of(&pages, "para 0"), page_of(&pages, "para 5"));
}

#[test]
fn long_paragraphs_never_leave_a_single_line_behind() {
    let mut card = Card::new("T".into());
    for filler in 30..60 {
        card.description = format!("{}\n\n{}", lines("filler", filler), lines("para", 30));
        let pages = laid_out(&card);
        let on_first = texts(&pages[0])
            .iter()
            .filter(|t| t.starts_with("para"))
            .count();
        assert_ne!(on_first, 1, "orphaned line with {filler} filler lines");
        assert_ne!(on_first, 29, "widow line with {filler} filler lines");
    }
}

#[test]
fn long_code_lines_wrap_instead_of_being_clipped() {
    let mut card = Card::new("T".into());
    card.description = format!("```\n{}END\n```", "abcdefghij".repeat(40));
    let pages = laid_out(&card);
    let drawn: String = texts(&pages[0]).concat();
    assert!(
        drawn.contains(&"abcdefghij".repeat(40)) && drawn.contains("END"),
        "code text was lost"
    );
}

#[test]
fn crowded_tables_shrink_padding_and_type_before_breaking_words() {
    let (_, meta, card) = corner_cases()
        .into_iter()
        .find(|(n, _, _)| n.contains("wide-table"))
        .unwrap();
    let fonts = Fonts::load().unwrap();
    let (pages, _) = layout(&fonts, &meta, "L", &card, chrono::Utc::now());
    assert_eq!(count(&pages[0], "Column"), 10, "a header word was split");
}

#[test]
fn wide_list_markers_do_not_touch_the_text() {
    let mut card = Card::new("T".into());
    card.description = "99. ninety-nine\n100. hundred".into();
    let pages = laid_out(&card);
    let x_of = |needle: &str| {
        pages[0].iter().find_map(|op| match op {
            Op::Text { text, x, .. } if text == needle => Some(*x),
            _ => None,
        })
    };
    let fonts = Fonts::load().unwrap();
    let marker_end = x_of("100.").unwrap() + fonts.sans.width("100.", BODY);
    assert!(x_of("hundred").unwrap() >= marker_end + 3.0);
}

fn german_card(description: &str) -> Card {
    let mut card = Card::new("Ein Titel für die Beschreibung der Aufgabe".into());
    card.description = description.into();
    assert_eq!(Lang::of(&card), Lang::De);
    card
}

#[test]
fn fixed_texts_follow_the_detected_language() {
    let mut de =
        german_card("Das ist ein deutscher Text, der lang genug ist, um erkannt zu werden.");
    de.checklist.push(ChecklistItem {
        text: "Eins".into(),
        completed: false,
    });
    let all: Vec<_> = laid_out(&de).into_iter().flatten().collect();
    let all = texts(&all).join("|");
    for word in ["BESCHREIBUNG", "CHECKLISTE", "Checkliste 0/1"] {
        assert!(all.contains(word), "{word} missing in {all}");
    }
    assert!(!all.contains("DESCRIPTION") && !all.contains("Checklist 0"));
    let mut en = Card::new("Title".into());
    en.description = "Body".into();
    let all: Vec<_> = laid_out(&en).into_iter().flatten().collect();
    assert!(texts(&all).join("|").contains("DESCRIPTION"));
}

/// A card file with tabs in its title and checklist (edited outside tct):
/// loading expands them (`crate::tabs`), so the PDF shows the spaces the
/// editor and terminal views show — not its old fixed four.
#[test]
fn tabs_in_title_and_checklist_take_the_editors_spaces() {
    let mut card = Card::new("x".into());
    card.title = "Fix\t\tlogin".into();
    card.checklist = vec![ChecklistItem {
        text: "Write\tfailing test".into(),
        completed: false,
    }];
    let json = serde_json::to_string(&card).unwrap();
    let card = crate::storage::card_store::parse_card(&card.id, &json).unwrap();
    let page = &laid_out(&card)[0];
    let drawn = texts(page).join("|");
    assert!(drawn.contains("Fix     login"), "{drawn}");
    assert!(drawn.contains("Write   failing test"), "{drawn}");
    assert!(!drawn.contains("Fix         login"), "{drawn}");
}

/// Board, list and label names from a `board.json` edited outside tct: the
/// footer (board › list) and the label chips show the expanded names.
#[test]
fn tabs_in_board_list_and_label_names_take_the_editors_spaces() {
    let mut meta = BoardMeta::new("x".into());
    meta.name = "De\tmo".into();
    meta.lists.push(crate::model::board::ListMeta {
        id: crate::model::id::ListId::generate(),
        name: "To\tDo".into(),
        archived: false,
    });
    let mut label =
        crate::model::label::Label::new("x".into(), crate::model::label::LabelColor::Red);
    label.name = "b\tug".into();
    meta.labels.push(label);
    let json = serde_json::to_string(&meta).unwrap();
    let meta = crate::storage::board_store::parse_board(&meta.id, &json).unwrap();

    let mut card = Card::new("T".into());
    card.label_ids.push(meta.labels[0].id.clone());
    let fonts = Fonts::load().unwrap();
    let pages = layout(
        &fonts,
        &meta,
        &meta.lists[0].name,
        &card,
        chrono::Utc::now(),
    )
    .0;
    let drawn = texts(&pages[0]).join("|");
    for shown in ["De  mo", "To  Do", "b   ug"] {
        assert!(drawn.contains(shown), "{shown:?} missing: {drawn}");
    }
}
