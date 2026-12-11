//! 効果文からのカードの役割の判定。
//!
//! 公式の効果文は言い回しがほぼ決まっている（「自分の山札から〇〇を…選び、…手札に加える」
//! 「相手のベンチポケモンを1匹選び、バトルポケモンと入れ替える」など）ので、文（「。」で区切る）
//! ごとに決まった言い回しを探して役割を付ける。推論はしないので、結果は毎回同じになる。

use crate::vocab::Table;

/// 役割のコードと日本語名。並びは表示の順。
pub const ROLES: Table = &[
    ("draw", "ドロー"),
    ("search_pokemon", "ポケモンを探す"),
    ("search_trainer", "トレーナーズを探す"),
    ("search_energy", "エネルギーを探す"),
    ("search_any", "好きなカードを探す"),
    ("evolve", "進化の補助"),
    ("accel", "エネルギーの加速"),
    ("energy_move", "エネルギーの移動"),
    ("recover", "トラッシュから回収"),
    ("switch", "入れ替え"),
    ("retreat", "にげるの補助"),
    ("gust", "呼び出し"),
    ("heal", "回復"),
    ("protect", "ダメージ軽減・HP 増加"),
    ("damage_up", "ダメージ増加"),
    ("spread", "ベンチ・ダメカンへの攻撃"),
    ("status", "特殊状態"),
    ("extra_prize", "サイドを多くとる"),
    ("hand_disrupt", "手札干渉"),
    ("energy_removal", "エネルギーを減らす"),
    ("tool_removal", "どうぐ・スタジアムを除く"),
    ("lock", "ロック（使えなくする）"),
    ("mill", "相手の山札を削る"),
];

/// トレーナーズ・エネルギーの効果文のうち、種類ごとの決まったルールの文。役割を持たない。
const BOILERPLATE: &[&str] = &[
    "グッズは、",
    "サポートは、",
    "サポーターは、",
    "スタジアムは、",
    "ポケモンのどうぐは、",
    "ポケモンのどうぐは",
    "ACE SPEC",
    "かがやくポケモンは",
    "わざマシンは",
];

/// トレーナーズの種類ごとの決まったルールの文（「グッズは、自分の番に何枚でも使える。」など）か。
pub fn is_rule_text(text: &str) -> bool {
    let text = text.trim();
    BOILERPLATE.iter().any(|b| text.starts_with(b))
}

/// 1 つの効果文（トレーナーズの文、特性の文、ワザの文）の役割のコードを、ROLES の順で返す。
pub fn classify(text: &str) -> Vec<&'static str> {
    let text = text.trim();
    if is_rule_text(text) {
        return Vec::new();
    }
    let mut found = [false; ROLES.len()];
    // 前の文で山札の上を見たか（「山札を上から7枚見る。その中から…」）
    let mut deck_seen = false;
    for sentence in text.split(['。', '\n']) {
        let s = sentence.trim();
        // 括弧の中の補足（「（入れ替えは相手から行う。…）」など）は役割を持たない
        if !s.is_empty() && !s.starts_with(['（', '［', '(']) {
            classify_sentence(s, deck_seen, &mut found);
            deck_seen |= s.contains("山札") && any(s, &["見る", "見て", "オモテにする"]);
        }
    }
    // 文をまたぐ手札干渉（「相手の手札を見て…選ぶ。その後、…相手の山札の下にもどす」）
    if text.contains("相手の手札") && any(text, &["相手の山札", "トラッシュする", "トラッシュし、"])
    {
        set(&mut found, "hand_disrupt");
    }
    ROLES
        .iter()
        .zip(found)
        .filter(|(_, f)| *f)
        .map(|((code, _), _)| *code)
        .collect()
}

/// 複数の効果文の役割を合わせる（ROLES の順、重複なし）。
pub fn classify_all<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let mut found = [false; ROLES.len()];
    for t in texts {
        for code in classify(t) {
            if let Some(i) = ROLES.iter().position(|(c, _)| *c == code) {
                found[i] = true;
            }
        }
    }
    ROLES
        .iter()
        .zip(found)
        .filter(|(_, f)| *f)
        .map(|((code, _), _)| *code)
        .collect()
}

fn set(found: &mut [bool], code: &str) {
    if let Some(i) = ROLES.iter().position(|(c, _)| *c == code) {
        found[i] = true;
    }
}

fn any(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| s.contains(w))
}

/// 相手（だけ）が主語の文か（「相手は…」「相手プレイヤーは…」）。
fn opponent_subject(s: &str) -> bool {
    let body = s.rsplit_once("なら、").map_or(s, |(_, b)| b);
    (body.starts_with("相手は") || body.starts_with("相手プレイヤーは")) && !s.contains("おたがい")
}

/// 探す・回収するカードの種類。
#[derive(Default)]
struct Target {
    pokemon: bool,
    trainer: bool,
    energy: bool,
    any_card: bool,
}

fn target_of(object: &str) -> Target {
    let o = object.replace("ポケモンのどうぐ", "どうぐ");
    let trainer = any(
        &o,
        &["グッズ", "サポート", "スタジアム", "トレーナーズ", "どうぐ"],
    );
    let energy = o.contains("エネルギー");
    let pokemon = o.contains("ポケモン");
    Target {
        pokemon,
        trainer,
        energy,
        any_card: !pokemon && !trainer && !energy && o.contains("カード"),
    }
}

/// `marker`（「山札から」など）が指す対象（「〇〇を」の〇〇）と、その後ろの文を返す。
///
/// ふつうは `marker` の直後から最初の「を」まで（「山札からポケモンを1枚選び」）。
/// 直後が「選び」なら、`marker` の前の「〇〇を、」を対象にする（「ポケモンを、自分の山札から選び」）。
fn object_near<'a>(s: &'a str, marker: &str) -> Option<(&'a str, &'a str)> {
    let pos = s.find(marker)?;
    let after = &s[pos + marker.len()..];
    if let Some(end) = after.find('を')
        && !after[..end].contains('選')
    {
        return Some((&after[..end], &after[end..]));
    }
    let before = &s[..pos];
    let end = before.rfind('を')?;
    let start = before[..end].rfind('、').map_or(0, |i| i + '、'.len_utf8());
    Some((&before[start..end], after))
}

const TO_HAND: &[&str] = &["手札に加える", "手札に加えてよい", "手札に加え"];
const TO_FIELD: &[&str] = &["ベンチに出す", "場に出す", "ベンチに出してよい"];
const ATTACH: &[&str] = &["につける", "につけられる", "につけてよい"];

fn classify_sentence(s: &str, deck_seen: bool, found: &mut [bool]) {
    let attaches = any(s, ATTACH);

    // ドロー
    if s.contains("山札") && any(s, &["引く", "引いてよい"]) && !opponent_subject(s) {
        set(found, "draw");
    }

    // 山札から探す（「山札から〇〇を」「山札の〇〇を」「山札を上からN枚見て、その中から〇〇を」）
    // 山札の上の数枚を見る（「山札を上から2枚見て、どちらか1枚を手札に加える」）
    let top_look =
        s.contains("山札") && s.contains("上から") && any(s, &["見て", "見る", "オモテにして"]);
    let looked = top_look
        || (any(s, &["その中から", "その中の", "最初に出た"])
            && !s.contains("手札を見")
            && !s.contains("サイド")
            && (deck_seen || (s.contains("山札") && s.contains("見"))));
    let deck_object = if looked {
        ["その中から", "その中の", "最初に出た", "見て、"]
            .iter()
            .find_map(|m| object_near(s, m))
    } else {
        ["山札から", "山札にある", "山札の"]
            .iter()
            .filter(|m| {
                !any(
                    s,
                    &[&format!("{m}上"), &format!("{m}下"), &format!("{m}一番")],
                )
            })
            .find_map(|m| object_near(s, m))
    };
    if let Some((object, rest)) = deck_object
        && !s.contains("相手の山札")
    {
        let t = target_of(object);
        let to_hand = any(rest, TO_HAND);
        let to_field = any(rest, TO_FIELD);
        if t.energy && any(rest, ATTACH) {
            set(found, "accel");
        }
        if to_hand || to_field {
            if t.pokemon {
                set(found, "search_pokemon");
            }
            if t.trainer {
                set(found, "search_trainer");
            }
            if t.energy && to_hand {
                set(found, "search_energy");
            }
            if looked && !t.pokemon && !t.trainer && !t.energy {
                // 山札の上の数枚から種類を問わず選ぶのは、引くのに近い
                set(found, "draw");
            } else if t.any_card {
                set(found, "search_any");
            }
        }
    }

    // トラッシュから回収・加速
    if let Some((object, rest)) = ["トラッシュから", "トラッシュの", "トラッシュにある"]
        .iter()
        .find_map(|m| object_near(s, m))
        .filter(|_| !s.contains("相手のトラッシュ"))
    {
        let t = target_of(object);
        if t.energy && any(rest, ATTACH) {
            set(found, "accel");
        } else if any(rest, TO_HAND) || any(rest, TO_FIELD) || rest.contains("山札にもどし") {
            set(found, "recover");
        }
    }

    // 手札からエネルギーをつける（特性など）
    if s.contains("手札")
        && s.contains("エネルギー")
        && attaches
        && !any(s, &["相手の手札", "相手は"])
    {
        set(found, "accel");
    }

    // エネルギーの移動
    if any(
        s,
        &["つけ替える", "つけかえる", "付け替える", "つけ替えてよい"],
    ) && s.contains("エネルギー")
        && !opponent_subject(s)
        && !any(s, &["相手のエネルギー", "相手の別のポケモン"])
    {
        set(found, "energy_move");
    }

    // 進化
    if any(
        s,
        &[
            "進化させる",
            "とばして進化",
            "進化させてよい",
            "でも進化できる",
            "からでも、手札から進化できる",
        ],
    ) {
        set(found, "evolve");
    }

    // 入れ替えと呼び出し
    // 相手のポケモンを動かす文は呼び出し（相手が選ぶ「ふきとばし」も含む）、自分のポケモンを動かす文は入れ替え
    if s.contains("入れ替え") && s.contains("ポケモン") {
        if any(
            s,
            &["相手のベンチ", "相手のバトルポケモン", "相手を", "相手自身"],
        ) {
            set(found, "gust");
        }
        if any(
            s,
            &[
                "自分のバトルポケモン",
                "自分を",
                "このポケモンを",
                "自分のベンチ",
                "おたがい",
                "つけたポケモンを",
            ],
        ) {
            set(found, "switch");
        }
    }
    if s.contains("にげる")
        && s.contains("エネルギー")
        && any(s, &["少なく", "なくなる", "必要ない", "いらない"])
    {
        set(found, "retreat");
    }

    // 回復
    if (s.contains("ダメージカウンター") && any(s, &["とる", "取る"]) && !s.contains("のせる"))
        || (s.contains("HP") && s.contains("回復"))
        || any(s, &["回復する", "回復させる"])
    {
        set(found, "heal");
    }

    // ダメージの増減とHP
    let plus = any(s, &["「+", "「＋"]);
    let minus = any(s, &["「-", "「－", "「−"]);
    if any(
        s,
        &[
            "ダメージを受けない",
            "ワザのダメージや効果を受けない",
            "効果を受けない",
            "弱点はなくなる",
            "弱点は、すべてなくなる",
        ],
    ) || (s.contains("受ける") && s.contains("ダメージ") && minus)
        || (s.contains("このワザを受けた") && s.contains("ダメージ") && minus)
        || (s.contains("最大HP") && (plus || s.contains("大きくなる")))
    {
        set(found, "protect");
    }
    if s.contains("ダメージ") && plus && !s.contains("受ける") && !s.contains("最大HP") {
        set(found, "damage_up");
    }

    // ベンチ・ダメージカウンター
    if (any(
        s,
        &[
            "相手のベンチ",
            "相手のポケモン全員",
            "相手のポケモン1匹に",
            "相手のポケモン2匹に",
        ],
    ) && s.contains("ダメージ")
        && !s.contains("入れ替え")
        && !s.contains("受け"))
        || (s.contains("相手の")
            && any(s, &["ダメージカウンター", "ダメカン"])
            && any(s, &["のせる", "のせ替える"]))
    {
        set(found, "spread");
    }

    // 特殊状態
    // 自分のポケモンを特殊状態にするもの（ワザの代償など）は除く
    if s.contains("にする")
        && s.contains("相手")
        && any(s, &["どく", "やけど", "マヒ", "ねむり", "こんらん"])
    {
        set(found, "status");
    }

    // サイド
    if s.contains("サイド") && s.contains("多くとる") {
        set(found, "extra_prize");
    }

    // 手札干渉
    let removes = [
        "トラッシュ",
        "山札にもどす",
        "山札の下にもどす",
        "山札にもどして",
        "ロストゾーン",
    ];
    if (s.contains("相手の手札") && any(s, &removes))
        || (s.contains("おたがい")
            && s.contains("手札")
            && any(s, &["山札にもどして", "山札の下にもどす", "山札にもどす"]))
        || (s.starts_with("相手は") && s.contains("手札") && s.contains("トラッシュ"))
    {
        set(found, "hand_disrupt");
    }

    // 相手のエネルギー・どうぐ・スタジアムを除く
    let discards = [
        "トラッシュする",
        "トラッシュし",
        "手札にもどす",
        "山札にもどす",
        "ロストゾーンに",
    ];
    let removes_attached = matches!((s.find("相手の"), s.find("ついている")), (Some(o), Some(a))
        if o < a && s[a..].contains("エネルギー") && any(&s[a..], &discards));
    let removes_energy =
        s.contains("相手のエネルギー") && any(s, &["トラッシュ", "ロストゾーンに"]);
    if removes_attached || removes_energy {
        set(found, "energy_removal");
    }
    if any(s, &["どうぐ", "スタジアム"])
        && any(
            s,
            &[
                "トラッシュする",
                "ロストゾーンに置く",
                "手札にもどす",
                "山札にもどす",
            ],
        )
        && !s.contains("このカード")
        && !s.contains("自分の手札")
    {
        set(found, "tool_removal");
    }

    // ロック（「エネルギーが少なくなる」は「なくなる」に含めない）
    let without_less = s.replace("少なくなる", "");
    if any(s, &["相手", "おたがい"])
        && any(
            &without_less,
            &[
                "使えない",
                "なくなる",
                "使うことができず",
                "使うことができない",
                "はたらかない",
                "出せない",
                "進化できない",
                "にげられない",
                "にげることができない",
                "にげるができない",
                "そのワザは失敗",
            ],
        )
        && !s.starts_with("このカードは")
        && !s.contains("しか使えない")
        && !(s.contains("にげる") && s.contains("エネルギー"))
        && !s.contains("弱点")
    {
        set(found, "lock");
    }

    // 相手の山札を削る
    if s.contains("相手の山札") && any(s, &["トラッシュ", "ロストゾーン"]) {
        set(found, "mill");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(text: &str) -> Vec<&'static str> {
        classify(text)
    }

    #[test]
    fn draw_and_search() {
        assert_eq!(
            roles("自分の手札をすべてトラッシュし、山札を7枚引く。"),
            vec!["draw"]
        );
        assert_eq!(
            roles("自分の番に1回使える。自分の手札が5枚になるように、山札を引く。"),
            vec!["draw"]
        );
        assert_eq!(
            roles(
                "おたがいのプレイヤーは、それぞれ自分の手札をすべてウラにして切り、山札の下にもどす。その後、それぞれ自分のサイドの残り枚数ぶん、山札を引く。"
            ),
            vec!["draw", "hand_disrupt"]
        );
        assert_eq!(
            roles(
                "このカードは、自分の手札を2枚トラッシュしなければ使えない。 自分の山札からポケモンを1枚選び、相手に見せて、手札に加える。そして山札を切る。"
            ),
            vec!["search_pokemon"]
        );
        assert_eq!(
            roles("自分の山札からたねポケモンを1枚選び、ベンチに出す。そして山札を切る。"),
            vec!["search_pokemon"]
        );
        assert_eq!(
            roles(
                "自分の山札から「グッズ」と「ポケモンのどうぐ」を1枚ずつ選び、相手に見せて、手札に加える。そして山札を切る。"
            ),
            vec!["search_trainer"]
        );
        assert_eq!(
            roles(
                "自分の山札を上から7枚見て、その中からサポートを1枚選び、相手に見せて、手札に加える。残りのカードは山札にもどして切る。"
            ),
            vec!["search_trainer"]
        );
        assert_eq!(
            roles(
                "自分の山札を上から5枚見て、その中からカードを3枚選び、手札に加える。残りのカードはロストゾーンに置く。"
            ),
            vec!["draw"]
        );
        assert_eq!(
            roles(
                "このカードは、自分の手札を1枚トラッシュしなければ使えない。 自分の山札から基本エネルギーを2枚まで選び、相手に見せて、手札に加える。そして山札を切る。"
            ),
            vec!["search_energy"]
        );
        assert_eq!(
            roles(
                "自分の番に1回使える。自分の山札から好きなカードを1枚選び、手札に加える。そして山札を切る。この番、すでに別の「マッハサーチ」を使っていたなら、この特性は使えない。"
            ),
            vec!["search_any"]
        );
        assert_eq!(
            roles(
                "コインを1回投げオモテなら、自分の山札のポケモンを1枚、相手プレイヤーに見せてから、手札に加える。その後、山札を切る。"
            ),
            vec!["search_pokemon"]
        );
    }

    #[test]
    fn energy_and_recovery() {
        assert_eq!(
            roles(
                "自分の番に、このカードを手札から出して進化させたとき、1回使える。自分の山札から「基本炎エネルギー」を3枚まで選び、自分のポケモンに好きなようにつける。そして山札を切る。"
            ),
            vec!["accel"]
        );
        assert_eq!(
            roles(
                "自分の場のポケモンについている基本エネルギーを1個選び、自分の別のポケモンにつけ替える。"
            ),
            vec!["energy_move"]
        );
        assert_eq!(
            roles(
                "自分のトラッシュからポケモンと基本エネルギーを合計3枚まで選び、相手に見せて、山札にもどして切る。"
            ),
            vec!["recover"]
        );
        assert_eq!(
            roles(
                "このカードは、自分の手札を2枚トラッシュしなければ使えない。 自分のトラッシュから基本エネルギーを4枚まで選び、相手に見せて、手札に加える。（このカードの効果でトラッシュしたエネルギーは選べない。）"
            ),
            vec!["recover"]
        );
        assert_eq!(
            roles("自分のトラッシュから基本エネルギーを2枚選び、ベンチポケモン1匹につける。"),
            vec!["accel"]
        );
        assert_eq!(
            roles(
                "自分の手札から2進化ポケモンを1枚選び、そのポケモンへと進化する自分の場のたねポケモンにのせ、1進化をとばして進化させる。（最初の自分の番や、出したばかりのポケモンには使えない。）"
            ),
            vec!["evolve"]
        );
    }

    #[test]
    fn switching_and_disruption() {
        assert_eq!(
            roles("自分のバトルポケモンをベンチポケモンと入れ替える。"),
            vec!["switch"]
        );
        assert_eq!(
            roles("相手のベンチポケモンを1匹選び、バトルポケモンと入れ替える。"),
            vec!["gust"]
        );
        assert_eq!(
            roles(
                "相手のベンチポケモンを1匹選び、バトルポケモンと入れ替える。その後、自分のバトルポケモンをベンチポケモンと入れ替える。"
            ),
            vec!["switch", "gust"]
        );
        assert_eq!(
            roles(
                "おたがいのプレイヤーは、それぞれ、自分のバトルポケモンをベンチポケモンと入れ替える。（入れ替えは相手から行う。ベンチがいないプレイヤーは入れ替えをしない。）"
            ),
            vec!["switch"]
        );
        assert_eq!(
            roles("このカードをつけているポケモンは、にげるためのエネルギーが2個ぶん少なくなる。"),
            vec!["retreat"]
        );
        assert_eq!(
            roles("相手の場のポケモンについている特殊エネルギーを1個選び、トラッシュする。"),
            vec!["energy_removal"]
        );
        assert_eq!(
            roles(
                "このカードは、自分の手札を1枚、ロストゾーンに置かなければ使えない。 おたがいの場のポケモンについている「ポケモンのどうぐ」と場に出ている「スタジアム」の中から1枚選び、ロストゾーンに置く。"
            ),
            vec!["tool_removal"]
        );
        assert_eq!(
            roles("おたがいの場の「ルールを持つポケモン」の特性は、すべてなくなる。"),
            vec!["lock"]
        );
        assert_eq!(
            roles("相手の手札を見て、その中からポケモンを1枚選び、相手の山札の下にもどす。"),
            vec!["hand_disrupt"]
        );
        assert_eq!(
            roles(
                "おたがいのプレイヤーは、それぞれ手札をすべて山札にもどして切る。その後、それぞれ山札を4枚引く。"
            ),
            vec!["draw", "hand_disrupt"]
        );
    }

    #[test]
    fn damage_and_status() {
        assert_eq!(
            roles(
                "このカードをつけているポケモンが使うワザの、相手のバトル場の「ポケモンex」へのダメージは「+50」される。"
            ),
            vec!["damage_up"]
        );
        assert_eq!(
            roles("このカードをつけているポケモンの最大HPは「＋100」される。"),
            vec!["protect"]
        );
        assert_eq!(
            roles(
                "このポケモンがいるかぎり、自分のベンチポケモン全員は、相手のワザのダメージを受けない。"
            ),
            vec!["protect"]
        );
        assert_eq!(
            roles("自分のポケモン1匹から、ダメージカウンターを2個とる。"),
            vec!["heal"]
        );
        assert_eq!(roles("相手をどくにする。"), vec!["status"]);
        assert_eq!(
            roles("このワザのダメージで、相手のポケモンがきぜつしたなら、サイドを1枚多くとる。"),
            vec!["extra_prize"]
        );
        assert_eq!(
            roles("相手のベンチポケモン1匹にも、30ダメージ。"),
            vec!["spread"]
        );
        assert_eq!(roles("相手の山札を上から1枚トラッシュする。"), vec!["mill"]);
    }

    #[test]
    fn wording_variants() {
        assert_eq!(
            roles(
                "自分の山札を上から7枚見る。その中からポケモンを1枚選び、相手に見せてから、手札に加えてよい。残りのカードは山札にもどし、山札を切る。"
            ),
            vec!["search_pokemon"]
        );
        assert_eq!(
            roles(
                "コインを2回投げ、オモテの数ぶんのポケモンを、自分の山札から選び、相手に見せてから、手札に加える。そして山札を切る。"
            ),
            vec!["search_pokemon"]
        );
        assert_eq!(
            roles(
                "コインを1回投げオモテなら、自分のトラッシュの基本エネルギーを1枚、自分のポケモンにつける。"
            ),
            vec!["accel"]
        );
        assert_eq!(
            roles(
                "自分の山札を上から5枚見て、その中の2枚を手札に加える。残りのカードはトラッシュ。"
            ),
            vec!["draw"]
        );
        assert_eq!(
            roles("自分のバトルポケモン全員の特殊状態を、すべて回復させる。"),
            vec!["heal"]
        );
        assert_eq!(
            roles("このカードをつけているポケモンの最大HPは「20」大きくなる。"),
            vec!["protect"]
        );
        assert_eq!(
            roles("相手のポケモンについている特殊エネルギーを1個、ロストゾーンにおく。"),
            vec!["energy_removal"]
        );
        assert_eq!(
            roles(
                "このカードをつけているポケモンのにげるために必要なエネルギーは、すべてなくなる。"
            ),
            vec!["retreat"]
        );
        assert_eq!(
            roles(
                "コインを2回投げる。 1回でもオモテなら、相手の手札を見て、オモテの数ぶんのカードを選ぶ。その後、選んだカードを好きな順番にして、相手の山札の下にもどす。"
            ),
            vec!["hand_disrupt"]
        );
    }

    #[test]
    fn attack_wording() {
        assert_eq!(
            roles(
                "自分の山札を上から1枚ずつオモテにして、最初に出た「サポート」を、相手に見せてから手札に加える。その後、オモテにしたカードをすべて山札にもどし、山札を切る。"
            ),
            vec!["search_trainer"]
        );
        assert_eq!(
            roles("コインを1回投げオモテなら、相手のエネルギーを1個トラッシュ。"),
            vec!["energy_removal"]
        );
        assert_eq!(
            roles("次の相手の番、このワザを受けた相手はにげるができない。"),
            vec!["lock"]
        );
        assert_eq!(
            roles(
                "次の相手の番、このワザを受けた相手のバトルポケモンが使うワザのダメージは「-20」される。"
            ),
            vec!["protect"]
        );
        assert_eq!(
            roles("相手のポケモン全員に、それぞれ10ダメージ。"),
            vec!["spread"]
        );
        assert_eq!(
            roles("自分のポケモン全員から、ダメージカウンターをそれぞれ1個ずつとる。"),
            vec!["heal"]
        );
        assert!(roles("コインを1回投げオモテなら、20ダメージを追加。").is_empty());
        assert!(roles("このポケモンについているエネルギーを1個選び、トラッシュする。").is_empty());
    }

    #[test]
    fn opponent_switch_and_top_look() {
        assert_eq!(
            roles(
                "相手を相手のベンチポケモンと入れ替える。入れ替えるベンチポケモンは相手プレイヤーが選ぶ。"
            ),
            vec!["gust"]
        );
        assert_eq!(
            roles("自分を自分のベンチポケモンと入れ替える。"),
            vec!["switch"]
        );
        assert_eq!(
            roles(
                "自分の山札のカードを上から2枚見て、どちらか1枚を手札に加える。その後、残りの1枚を、山札の一番下にもどす。"
            ),
            vec!["draw"]
        );
        assert_eq!(
            roles("次の相手の番、このポケモンの弱点はなくなる。"),
            vec!["protect"]
        );
        assert!(
            roles("自分の山札を上から5枚見て、好きな順番に入れ替えて、山札の上にもどす。")
                .is_empty()
        );
    }

    #[test]
    fn older_wording() {
        assert!(
            !roles("このポケモンがいるかぎり、相手は手札からエネルギーをポケモンにつけるたび、そのポケモンにダメカンを2個のせる。")
                .contains(&"accel")
        );
        assert!(
            roles("おたがいの場の超ポケモンが使うワザに必要なエネルギーは、それぞれ無色エネルギー1個ぶん少なくなる。")
                .is_empty()
        );
        assert_eq!(
            roles(
                "このカードは、自分の手札を2枚トラッシュしなければ使えない。 自分の山札にあるポケモンを1枚、相手に見せてから、手札に加える。そして山札を切る。"
            ),
            vec!["search_pokemon"]
        );
        assert_eq!(
            roles(
                "このカードを使ったら、自分の番は終わる。 自分の山札にある炎エネルギーを4枚まで、自分のポケモン1匹につける。そして山札を切る。"
            ),
            vec!["accel"]
        );
        assert_eq!(
            roles("このポケモンは、相手のポケモンが使うワザの効果を受けない。"),
            vec!["protect"]
        );
        assert_eq!(
            roles("このポケモンは、最初の自分の番や出したばかりの番でも進化できる。"),
            vec!["evolve"]
        );
    }

    #[test]
    fn rules_text_has_no_role() {
        assert!(roles("グッズは、自分の番に何枚でも使える。").is_empty());
        assert!(roles("スタジアムは、自分の番に1枚だけ、バトル場の横に出せる。別の名前のスタジアムが場に出たなら、このカードをトラッシュする。").is_empty());
        assert!(
            roles(
                "このカードは、ポケモンについているかぎり、無色エネルギー2個ぶんとしてはたらく。"
            )
            .is_empty()
        );
        assert!(roles("次の自分の番、このポケモンはワザが使えない。").is_empty());
        assert!(roles("コインを1回投げウラなら、このワザは失敗。").is_empty());
    }
}
