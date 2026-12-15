//! 찾기·바꾸기에서 화면과 상관없는 부분. 위치는 글자(char) 단위로 센다.

/// 글자끼리 비교할 수 있게 펼친다. 대소문자를 가리지 않으면 소문자로 맞춘다. 글자 수는 바뀌지 않는다.
fn fold(text: &str, case: bool) -> Vec<char> {
    if case {
        text.chars().collect()
    } else {
        text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
    }
}

/// `text`에서 `query`가 나오는 곳을 앞에서부터 겹치지 않게 모두 찾아 글자 구간으로 돌려준다.
pub fn find_all(text: &str, query: &str, case: bool) -> Vec<(usize, usize)> {
    let q = fold(query, case);
    let mut out = Vec::new();
    if q.is_empty() {
        return out;
    }
    let t = fold(text, case);
    let mut i = 0;
    while i + q.len() <= t.len() {
        if t[i..i + q.len()] == q[..] {
            out.push((i, i + q.len()));
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// 앞에서부터 정렬된 글자 구간을 바이트 구간으로 바꾼다.
pub fn byte_ranges(text: &str, ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(ranges.len());
    let mut it = text.char_indices();
    // 지금까지 센 글자 수와 그 자리의 바이트 위치
    let (mut ci, mut bi) = (0, 0);
    let mut byte_of = |want: usize| {
        while ci < want {
            let Some((b, ch)) = it.next() else { break };
            ci += 1;
            bi = b + ch.len_utf8();
        }
        bi
    };
    for &(a, b) in ranges {
        let start = byte_of(a);
        out.push((start, byte_of(b)));
    }
    out
}

/// 찾은 곳을 모두 `with`로 바꾼 글과 바꾼 개수
pub fn replace_all(text: &str, query: &str, with: &str, case: bool) -> (String, usize) {
    let found = byte_ranges(text, &find_all(text, query, case));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for &(a, b) in &found {
        out.push_str(&text[at..a]);
        out.push_str(with);
        at = b;
    }
    out.push_str(&text[at..]);
    (out, found.len())
}

/// 폴더 전체 찾기에서 찾은 한 곳
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub path: String,
    /// 문서에서 몇 번째 줄인지 (0부터)
    pub line: usize,
    /// 그 줄의 내용
    pub text: String,
    /// 줄 안에서 찾은 글자 구간
    pub start: usize,
    pub end: usize,
    /// 문서 전체에서의 글자 위치
    pub offset: usize,
}

/// 문서 하나에서 찾은 곳을 줄과 함께 돌려준다.
pub fn hits_in(path: &str, text: &str, query: &str, case: bool) -> Vec<Hit> {
    let found = find_all(text, query, case);
    if found.is_empty() {
        return Vec::new();
    }
    // 줄마다 (시작 글자 위치, 내용)
    let mut lines = Vec::new();
    let mut at = 0;
    for l in text.split('\n') {
        lines.push((at, l));
        at += l.chars().count() + 1;
    }
    let mut out = Vec::with_capacity(found.len());
    let mut li = 0;
    for (a, b) in found {
        while li + 1 < lines.len() && lines[li + 1].0 <= a {
            li += 1;
        }
        let (start, l) = lines[li];
        let len = l.chars().count();
        out.push(Hit { path: path.to_string(), line: li, text: l.to_string(), start: a - start, end: (b - start).min(len), offset: a });
    }
    out
}

/// 결과 목록에 보여 줄 줄 내용: 찾은 곳 둘레만 남기고 (앞, 찾은 글자, 뒤)로 나눈다. 잘라 낸 쪽에는 `…`를 붙인다.
pub fn excerpt(hit: &Hit, before: usize, after: usize) -> (String, String, String) {
    let chars: Vec<char> = hit.text.chars().collect();
    let (s, e) = (hit.start.min(chars.len()), hit.end.min(chars.len()));
    // 앞쪽 공백은 빼고 보여 준다
    let lead = chars.iter().take_while(|c| c.is_whitespace()).count().min(s);
    let from = s.saturating_sub(before).max(lead);
    let to = (e + after).min(chars.len());
    let mut head: String = chars[from..s].iter().collect();
    if from > lead {
        head.insert(0, '…');
    }
    let mut tail: String = chars[e..to].iter().collect();
    if to < chars.len() {
        tail.push('…');
    }
    (head, chars[s..e].iter().collect(), tail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_char_position() {
        assert_eq!(find_all("가나다 가나", "가나", true), vec![(0, 2), (4, 6)]);
        assert_eq!(find_all("aaa", "aa", true), vec![(0, 2)]);
        assert_eq!(find_all("Note note NOTE", "note", false), vec![(0, 4), (5, 9), (10, 14)]);
        assert_eq!(find_all("Note note NOTE", "note", true), vec![(5, 9)]);
        assert!(find_all("abc", "", false).is_empty());
        assert!(find_all("ab", "abc", false).is_empty());
    }

    #[test]
    fn converts_to_bytes_and_replaces() {
        let text = "한라산 Hallasan 한라산";
        let found = find_all(text, "한라산", false);
        assert_eq!(found, vec![(0, 3), (13, 16)]);
        assert_eq!(byte_ranges(text, &found), vec![(0, 9), (19, 28)]);
        assert_eq!(replace_all(text, "한라산", "산", false), ("산 Hallasan 산".to_string(), 2));
        assert_eq!(replace_all(text, "hallasan", "", false), ("한라산  한라산".to_string(), 1));
        assert_eq!(replace_all(text, "없음", "x", false), (text.to_string(), 0));
    }

    #[test]
    fn hits_carry_line_and_column() {
        let hits = hits_in("a.md", "첫 줄\n  둘째 줄 줄\n\n끝", "줄", false);
        let got: Vec<_> = hits.iter().map(|h| (h.line, h.start, h.end, h.offset)).collect();
        assert_eq!(got, vec![(0, 2, 3, 2), (1, 5, 6, 9), (1, 7, 8, 11)]);
        assert_eq!(hits[1].text, "  둘째 줄 줄");
        assert_eq!(excerpt(&hits[1], 30, 30), ("둘째 ".to_string(), "줄".to_string(), " 줄".to_string()));
        assert_eq!(excerpt(&hits[2], 2, 0), ("…줄 ".to_string(), "줄".to_string(), String::new()));
    }
}
