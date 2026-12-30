use std::collections::HashSet;

const HIGHLIGHT_OPEN: &str = "<span style=\"color: rgb(0, 170, 0);\">";
const HIGHLIGHT_CLOSE: &str = "</span>";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GodanClass {
    a: char,
    i: char,
    e: char,
    o: char,
    te: &'static str,
    ta: &'static str,
}

const U_ONBIN_BASES: [&str; 5] = ["問う", "請う", "乞う", "厭う", "恋う"];
const HONORIFIC_GODAN_BASES: [&str; 2] = ["おっしゃる", "ござる"];

impl GodanClass {
    pub fn from_base(base: &str, conjugation_type: &str) -> Option<Self> {
        let (a, i, e, o, default_te, default_ta) = match base.chars().last()? {
            'う' => ('わ', 'い', 'え', 'お', "って", "った"),
            'く' => ('か', 'き', 'け', 'こ', "いて", "いた"),
            'ぐ' => ('が', 'ぎ', 'げ', 'ご', "いで", "いだ"),
            'す' => ('さ', 'し', 'せ', 'そ', "して", "した"),
            'つ' => ('た', 'ち', 'て', 'と', "って", "った"),
            'ぬ' => ('な', 'に', 'ね', 'の', "んで", "んだ"),
            'ぶ' => ('ば', 'び', 'べ', 'ぼ', "んで", "んだ"),
            'む' => ('ま', 'み', 'め', 'も', "んで", "んだ"),
            'る' => ('ら', 'り', 'れ', 'ろ', "って", "った"),
            _ => return None,
        };
        let i = if conjugation_type.contains("ラ行特殊") || HONORIFIC_GODAN_BASES.contains(&base)
        {
            'い'
        } else {
            i
        };
        let (te, ta) = if conjugation_type.contains("ウ音便") || U_ONBIN_BASES.contains(&base) {
            ("うて", "うた")
        } else if conjugation_type.contains("カ行促音便") {
            ("って", "った")
        } else if conjugation_type.contains("カ行イ音便") {
            ("いて", "いた")
        } else if conjugation_type.contains("ガ行") {
            ("いで", "いだ")
        } else {
            (default_te, default_ta)
        };
        Some(Self { a, i, e, o, te, ta })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerbClass {
    Ichidan,
    Godan(GodanClass),
    Suru,
    Kuru,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordClass {
    Verb(VerbClass),
    IAdjective,
    NaAdjective,
    Noun,
    Other,
}

fn unique(values: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .filter(|value| !value.is_empty() && seen.insert(value.clone()))
        .collect()
}

fn chars(value: &str) -> Vec<char> {
    value.chars().collect()
}

fn drop_last(value: &str) -> String {
    let mut value = value.to_string();
    value.pop();
    value
}

fn drop_last_n(value: &str, count: usize) -> String {
    let mut value = value.to_string();
    for _ in 0..count {
        value.pop();
    }
    value
}

fn second_last_char(value: &str) -> Option<char> {
    let chars = chars(value);
    chars
        .len()
        .checked_sub(2)
        .and_then(|index| chars.get(index).copied())
}

fn has_char(value: &str, expected: char) -> bool {
    value.chars().any(|value| value == expected)
}

fn is_likely_ichidan_verb(word: &str) -> bool {
    const PRECEDING: &str = "いきぎしじちぢにひびぴみりえけげせぜてでねへべぺめれ";
    let exceptions = [
        "入る",
        "帰る",
        "切る",
        "走る",
        "知る",
        "要る",
        "減る",
        "滑る",
        "喋る",
        "焦る",
        "限る",
        "握る",
        "参る",
        "混じる",
        "蹴る",
    ];
    word.ends_with('る')
        && !exceptions.contains(&word)
        && second_last_char(word).is_some_and(|ch| has_char(PRECEDING, ch))
}

fn guess_verb_class(base: &str) -> VerbClass {
    if base.ends_with("する") {
        return VerbClass::Suru;
    }
    if base.ends_with("くる") || base.ends_with("来る") {
        return VerbClass::Kuru;
    }
    if base.ends_with('る') && is_likely_ichidan_verb(base) {
        return VerbClass::Ichidan;
    }
    let conjugation_type = if base == "行く" {
        "五段・カ行促音便"
    } else {
        ""
    };
    match GodanClass::from_base(base, conjugation_type) {
        Some(class) => VerbClass::Godan(class),
        None => VerbClass::Godan(GodanClass {
            a: 'あ',
            i: 'い',
            e: 'え',
            o: 'お',
            te: "",
            ta: "",
        }),
    }
}

pub(crate) fn guess_word_class(base: &str) -> WordClass {
    if base.ends_with("する") || base.ends_with("くる") || base.ends_with("来る") {
        return WordClass::Verb(guess_verb_class(base));
    }
    if base.ends_with('る') {
        return WordClass::Verb(guess_verb_class(base));
    }
    if base
        .chars()
        .last()
        .is_some_and(|ch| has_char("うくぐすつぬぶむる", ch))
    {
        return WordClass::Verb(guess_verb_class(base));
    }
    if base.ends_with('い') && base.chars().count() > 1 {
        return WordClass::IAdjective;
    }
    WordClass::Other
}

fn build_ichidan_forms(base: &str) -> Vec<String> {
    let stem = drop_last(base);
    let mut forms = vec![base.to_string()];
    for suffix in [
        "ます",
        "ました",
        "ません",
        "ませんでした",
        "ましょう",
        "ない",
        "なかった",
        "なくて",
        "て",
        "た",
        "ている",
        "ていた",
        "ています",
        "ていました",
        "れば",
        "られる",
        "られた",
        "させる",
        "させた",
        "よう",
        "ろ",
    ] {
        forms.push(format!("{stem}{suffix}"));
    }
    unique(forms)
}

fn build_godan_forms(base: &str, class: GodanClass) -> Vec<String> {
    let stem = drop_last(base);
    let te = format!("{stem}{}", class.te);
    let ta = format!("{stem}{}", class.ta);
    let forms = vec![
        base.to_string(),
        format!("{stem}{}ます", class.i),
        format!("{stem}{}ました", class.i),
        format!("{stem}{}ません", class.i),
        format!("{stem}{}ませんでした", class.i),
        format!("{stem}{}ましょう", class.i),
        format!("{stem}{}ない", class.a),
        format!("{stem}{}なかった", class.a),
        format!("{stem}{}なくて", class.a),
        te.clone(),
        ta.clone(),
        format!("{te}いる"),
        format!("{te}いた"),
        format!("{te}います"),
        format!("{te}いました"),
        format!("{stem}{}ば", class.e),
        format!("{stem}{}る", class.e),
        format!("{stem}{}れる", class.a),
        format!("{stem}{}せる", class.a),
        format!("{stem}{}う", class.o),
        format!("{stem}{}", class.e),
    ];
    unique(forms)
}

fn build_suru_forms(base: &str) -> Vec<String> {
    let stem = drop_last_n(base, 2);
    let forms = vec![
        base.to_string(),
        format!("{stem}します"),
        format!("{stem}しました"),
        format!("{stem}しません"),
        format!("{stem}しませんでした"),
        format!("{stem}しましょう"),
        format!("{stem}しない"),
        format!("{stem}しなかった"),
        format!("{stem}して"),
        format!("{stem}した"),
        format!("{stem}している"),
        format!("{stem}していた"),
        format!("{stem}しています"),
        format!("{stem}していました"),
        format!("{stem}すれば"),
        format!("{stem}される"),
        format!("{stem}させる"),
        format!("{stem}しよう"),
        format!("{stem}しろ"),
        format!("{stem}できる"),
        format!("{stem}できた"),
    ];
    unique(forms)
}

fn build_kuru_forms(base: &str) -> Vec<String> {
    let uses_kanji = base.ends_with("来る");
    let stem = drop_last_n(base, 2);
    let prefix = if uses_kanji {
        format!("{stem}来")
    } else {
        stem.clone()
    };
    let forms = vec![
        base.to_string(),
        format!("{prefix}ます"),
        format!("{prefix}ました"),
        format!("{prefix}ません"),
        format!("{prefix}ませんでした"),
        format!("{prefix}ましょう"),
        format!("{stem}こない"),
        format!("{stem}こなかった"),
        format!("{prefix}て"),
        format!("{prefix}た"),
        format!("{stem}くれば"),
        format!("{stem}こられる"),
        format!("{stem}こさせる"),
        format!("{stem}こよう"),
        format!("{stem}こい"),
    ];
    unique(forms)
}

fn build_i_adjective_forms(base: &str) -> Vec<String> {
    if !base.ends_with('い') || base.chars().count() < 2 {
        return vec![base.to_string()];
    }
    let stem = drop_last(base);
    unique(vec![
        base.to_string(),
        format!("{stem}く"),
        format!("{stem}くない"),
        format!("{stem}くなかった"),
        format!("{stem}かった"),
        format!("{stem}くて"),
        format!("{stem}ければ"),
        format!("{stem}そう"),
        format!("{stem}すぎる"),
    ])
}

fn build_na_adjective_forms(base: &str) -> Vec<String> {
    unique(vec![
        base.to_string(),
        format!("{base}だ"),
        format!("{base}です"),
        format!("{base}だった"),
        format!("{base}でした"),
        format!("{base}な"),
        format!("{base}に"),
        format!("{base}で"),
        format!("{base}じゃない"),
        format!("{base}ではない"),
        format!("{base}じゃなかった"),
        format!("{base}ではなかった"),
        format!("{base}ではなくて"),
    ])
}

fn build_noun_forms(base: &str) -> Vec<String> {
    unique(vec![
        base.to_string(),
        format!("{base}だ"),
        format!("{base}です"),
        format!("{base}だった"),
        format!("{base}でした"),
    ])
}

pub(crate) fn build_forms(base: &str, class: WordClass) -> Vec<String> {
    match class {
        WordClass::Verb(VerbClass::Ichidan) => build_ichidan_forms(base),
        WordClass::Verb(VerbClass::Godan(godan)) => build_godan_forms(base, godan),
        WordClass::Verb(VerbClass::Suru) => build_suru_forms(base),
        WordClass::Verb(VerbClass::Kuru) => build_kuru_forms(base),
        WordClass::IAdjective => build_i_adjective_forms(base),
        WordClass::NaAdjective => build_na_adjective_forms(base),
        WordClass::Noun => build_noun_forms(base),
        WordClass::Other => vec![base.to_string()],
    }
}

fn sort_longest_first(forms: Vec<String>) -> Vec<String> {
    let mut forms = unique(forms);
    forms.sort_by_key(|form| std::cmp::Reverse(form.chars().count()));
    forms
}

pub(crate) fn highlight_forms(base: &str, class: WordClass) -> Vec<String> {
    let forms = match class {
        WordClass::Verb(_) | WordClass::IAdjective => build_forms(base, class),
        WordClass::NaAdjective | WordClass::Noun | WordClass::Other => vec![base.to_string()],
    };
    sort_longest_first(forms)
}

fn build_highlight_forms(base: &str) -> Vec<String> {
    let class = if base.ends_with("する") || base.ends_with("くる") || base.ends_with("来る")
    {
        guess_word_class(base)
    } else if base.ends_with('い') && base.chars().count() > 1 {
        WordClass::IAdjective
    } else if base
        .chars()
        .last()
        .is_some_and(|ch| has_char("うくぐすつぬぶむる", ch))
    {
        guess_word_class(base)
    } else {
        WordClass::Other
    };
    let mut forms = vec![base.to_string()];
    if matches!(class, WordClass::Verb(_) | WordClass::IAdjective) {
        forms.extend(build_forms(base, class));
    }
    sort_longest_first(forms)
}

fn starts_with_chars(sentence: &[char], index: usize, candidate: &[char]) -> bool {
    sentence.get(index..index + candidate.len()) == Some(candidate)
}

pub(crate) fn highlight_with_forms(sentence: &str, form_sets: &[Vec<String>]) -> String {
    let forms: Vec<Vec<char>> = form_sets
        .iter()
        .flatten()
        .filter(|form| !form.is_empty())
        .map(|form| chars(form))
        .collect();
    if forms.is_empty() {
        return sentence.to_string();
    }
    let sentence_chars = chars(sentence);
    let mut result = String::new();
    let mut index = 0;
    while index < sentence_chars.len() {
        if let Some(form) = forms
            .iter()
            .find(|candidate| starts_with_chars(&sentence_chars, index, candidate))
        {
            result.push_str(HIGHLIGHT_OPEN);
            result.extend(form.iter());
            result.push_str(HIGHLIGHT_CLOSE);
            index += form.len();
        } else {
            result.push(sentence_chars[index]);
            index += 1;
        }
    }
    result
}

pub fn highlight_target_word(sentence: &str, target_word: &str) -> String {
    if target_word.is_empty() {
        return sentence.to_string();
    }
    highlight_with_forms(sentence, &[build_highlight_forms(target_word)])
}
