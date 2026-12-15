//! Fixed sample data for the recommendation (D2) and settings (D9) screens.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// References and citations of papers already read.
    Citation,
    /// New papers matching followed fields, keywords or authors.
    Keyword,
    /// New papers from followed venues.
    Venue,
}

impl Origin {
    pub const ALL: [Origin; 3] = [Self::Citation, Self::Keyword, Self::Venue];

    pub fn label(self) -> &'static str {
        match self {
            Self::Citation => "인용·참고문헌",
            Self::Keyword => "분야·키워드",
            Self::Venue => "학회 새 논문",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Recommendation {
    pub id: String,
    pub title: String,
    pub authors: String,
    pub venue: String,
    pub year: u16,
    pub origin: Origin,
    pub reason: String,
    pub reason_full: String,
    pub abstract_text: String,
    pub link: String,
}

pub trait RecommendationSource {
    fn recommendations(&self) -> Vec<Recommendation>;
}

pub struct SampleSource;

#[allow(clippy::too_many_arguments)]
fn rec(
    id: &str,
    title: &str,
    authors: &str,
    venue: &str,
    year: u16,
    origin: Origin,
    reason: &str,
    reason_full: &str,
    abstract_text: &str,
) -> Recommendation {
    Recommendation {
        id: id.into(),
        title: title.into(),
        authors: authors.into(),
        venue: venue.into(),
        year,
        origin,
        reason: reason.into(),
        reason_full: reason_full.into(),
        abstract_text: abstract_text.into(),
        link: format!("example:{id} (예시 값, 실제 링크 아님)"),
    }
}

impl RecommendationSource for SampleSource {
    fn recommendations(&self) -> Vec<Recommendation> {
        use Origin::*;
        vec![
            rec(
                "rec-1",
                "희소 어텐션의 길이 일반화에 관한 한 가지 가설",
                "가상 저자 A, 가상 저자 B",
                "예시 학회",
                2026,
                Citation,
                "라이브러리의 「긴 문맥 어텐션」 논문의 참고문헌에 있어요",
                "읽은 논문 「긴 문맥 어텐션」이 인용한 논문이에요. 같은 문제를 다른 가정으로 풀어서 함께 읽기 좋아요.",
                "(지어낸 초록) 긴 입력에서 어텐션을 성기게 만들 때 길이 일반화가 깨지는 조건을 가설로 세우고, 작은 실험으로 확인했다고 가정한 예시 글이에요.",
            ),
            rec(
                "rec-2",
                "음성 모델 평가에서 청취 시험을 줄이는 방법",
                "가상 저자 C",
                "예시 저널",
                2025,
                Citation,
                "읽은 음성 합성 논문을 인용한 새 논문이에요",
                "라이브러리의 음성 합성 논문 2편을 인용하고, 같은 평가 지표를 써요.",
                "(지어낸 초록) 사람이 듣는 평가를 일부 자동 지표로 바꿀 때 생기는 오차를 다룬 것처럼 꾸민 예시 글이에요.",
            ),
            rec(
                "rec-3",
                "후속 연구: 인용 그래프로 읽는 문맥 압축",
                "가상 저자 D, 가상 저자 E",
                "예시 학회",
                2026,
                Citation,
                "라이브러리의 두 논문이 모두 인용한 논문이에요",
                "내가 이미 읽은 논문 둘이 같은 원전을 인용해요. 원전을 읽으면 두 논문의 차이가 잘 보여요.",
                "(지어낸 초록) 인용 관계를 따라가며 문맥 압축 기법의 계보를 정리했다고 가정한 예시 글이에요.",
            ),
            rec(
                "rec-4",
                "작은 모델의 지시 따르기를 끌어올리는 데이터 구성",
                "가상 저자 F",
                "예시 워크숍",
                2025,
                Keyword,
                "팔로우한 키워드 '지시 튜닝'으로 찾았어요",
                "설정 > 추천의 키워드와 초록의 핵심 단어가 많이 겹치는 새 논문이에요.",
                "(지어낸 초록) 적은 데이터로 작은 모델의 지시 따르기를 개선하는 구성을 비교했다고 가정한 예시 글이에요.",
            ),
            rec(
                "rec-5",
                "검색 증강 생성의 실패 사례 분류",
                "가상 저자 G, 가상 저자 H",
                "예시 학회",
                2026,
                Keyword,
                "팔로우한 분야 cs.CL에서 이번 주 올라왔어요",
                "같은 벤치마크를 쓰지만 실패 원인을 분류하는 관점이 달라서 함께 읽기 좋아요.",
                "(지어낸 초록) 검색 증강 생성이 실패하는 경우를 몇 가지로 나누어 정리했다고 가정한 예시 글이에요.",
            ),
            rec(
                "rec-6",
                "이번 주 새로 올라온 멀티모달 추론 벤치마크",
                "가상 저자 I",
                "예시 사전 공개",
                2026,
                Keyword,
                "팔로우한 키워드 '멀티모달'로 이번 주 새로 올라왔어요",
                "설정 > 추천의 키워드와 일치하는 새 논문이에요. 아직 인용은 없어요.",
                "(지어낸 초록) 그림과 글을 함께 쓰는 추론 문제 모음을 새로 만들었다고 가정한 예시 글이에요.",
            ),
            rec(
                "rec-7",
                "에너지 효율을 높이는 온디바이스 디코딩",
                "가상 저자 J, 가상 저자 K",
                "예시 사전 공개",
                2026,
                Keyword,
                "팔로우한 저자의 새 논문이에요",
                "팔로우한 저자 목록에 있는 사람이 이번 주에 올린 논문이에요.",
                "(지어낸 초록) 기기 안에서 디코딩 전력을 줄이는 방법을 다룬 것처럼 꾸민 예시 글이에요.",
            ),
        ]
    }
}

#[derive(Clone, Debug)]
pub struct Device {
    pub name: String,
    pub kind: String,
    pub is_this_mac: bool,
    pub last_connected: String,
}

#[derive(Clone, Debug)]
pub struct SecurityEvent {
    pub action: String,
    pub time: String,
}

#[derive(Clone, Debug)]
pub struct Account {
    pub email: String,
    pub tier: String,
    pub audio_today: u32,
    pub audio_limit: u32,
    pub storage_used_mb: u64,
    pub storage_limit_mb: u64,
}

pub trait AccountSource {
    fn devices(&self) -> Vec<Device>;
    fn security_log(&self) -> Vec<SecurityEvent>;
    fn account(&self) -> Account;
    fn rss_url(&self) -> String;
}

impl AccountSource for SampleSource {
    fn devices(&self) -> Vec<Device> {
        [
            ("작업용 Mac", "Mac", true, "오늘 09:12"),
            ("내 iPhone", "iPhone", false, "오늘 08:40"),
            ("집 Mac", "Mac", false, "어제 21:05"),
        ]
        .map(|(name, kind, is_this_mac, last_connected)| Device {
            name: name.into(),
            kind: kind.into(),
            is_this_mac,
            last_connected: last_connected.into(),
        })
        .into()
    }

    fn security_log(&self) -> Vec<SecurityEvent> {
        [
            ("새 기기 등록 · 내 iPhone", "오늘 08:40"),
            ("RSS 주소 새로 만듦", "어제 20:30"),
            ("새 기기 등록 · 집 Mac", "12월 4일 19:10"),
        ]
        .map(|(action, time)| SecurityEvent {
            action: action.into(),
            time: time.into(),
        })
        .into()
    }

    fn account(&self) -> Account {
        Account {
            email: "reader@example.invalid".into(),
            tier: "기본".into(),
            audio_today: 1,
            audio_limit: 2,
            storage_used_mb: 380,
            storage_limit_mb: 1000,
        }
    }

    fn rss_url(&self) -> String {
        "https://example.invalid/rss/sample-feed".into()
    }
}

#[cfg(test)]
mod account_tests {
    use super::*;

    #[test]
    fn exactly_one_device_is_this_mac() {
        assert_eq!(
            SampleSource
                .devices()
                .iter()
                .filter(|d| d.is_this_mac)
                .count(),
            1
        );
    }
}
