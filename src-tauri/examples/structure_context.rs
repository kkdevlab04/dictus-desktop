//! Smart Mode STRUCTURE (bullets + headings) context-size harness.
//!
//! Question: does a segment need the preceding segments to be structured well?
//! Each case = 2 earlier segments (context) + 1 target segment. For every case we
//! run the target with 0, 1 and 2 earlier segments and print the output so the
//! heading/bullet quality can be compared by eye.
//!
//! Prompt assembly mirrors `rewrite_modes.rs` (embedded path, one user turn).
//! Samples are synthetic Korean dictation (STT-style, no punctuation).
//!
//!   `cargo run --release --example structure_context`   (app NOT running)

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::time::Instant;

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{AddBos, LlamaChatMessage, LlamaModel};
use llama_cpp_2::sampling::LlamaSampler;

/// Override with env MODEL_FILE=<gguf name> (default: gemma-3-4b).
const DEFAULT_MODEL_FILE: &str = "gemma-3-4b-it-Q4_K_M.gguf";

const STRUCTURE_RULES: &str = "Structure this transcript segment for reading. Rules:\n\
1. Keep every point and the original order. Do not reword, summarize, or add content.\n\
2. If the segment lists several items, format them as a bullet list, one item per line, each starting with \"- \".\n\
3. Put one short heading line (starting with \"## \") above the segment only when it opens a new topic that is not already covered by the earlier context.\n\
4. Return only the structured segment.";

struct Case {
    label: &'static str,
    /// earlier segments of the same recording, oldest first (2 each)
    prior: [&'static str; 2],
    /// the segment to structure
    target: &'static str,
}

fn cases() -> Vec<Case> {
    vec![
        Case { label: "여행 준비", prior: ["이번 주말 제주도 여행 준비하려고 해요 일단 숙소부터 정해야 될 것 같아요", "숙소는 애월 쪽으로 알아보는 중인데 가격이 좀 차이가 나네요"], target: "그다음에 렌터카 예약하고 공항에서 픽업 시간 확인하고 날씨 앱으로 우비 챙길지도 보고 마지막으로 맛집 리스트 저장해 두기" },
        Case { label: "출시 회의", prior: ["오늘 회의에서 출시 일정 얘기가 나왔는데요", "개발 쪽은 다음 주 금요일까지 가능하다고 했어요"], target: "디자인 쪽은 시안을 두 개 더 만들어야 하고 QA는 회귀 테스트 목록을 정리하기로 했어요 마케팅은 배너 문구를 세 가지 후보로 줄여서 공유하기로 했어요" },
        Case { label: "장보기", prior: ["이번 주 장보기 목록을 정리하고 있어요", "냉장고에 계란이랑 우유는 아직 남아 있어요"], target: "사야 되는 건 두부 한 모 양파 세 개 대파 한 단 닭가슴살 두 팩 그리고 세제도 떨어졌어요" },
        Case { label: "출시 체크리스트", prior: ["앱 출시 준비 상황을 점검하고 있어요", "버그는 대부분 잡혔고 남은 건 결제 쪽이에요"], target: "스토어 스크린샷은 한국어 버전만 다시 찍으면 되고 개인정보 처리방침 링크도 업데이트해야 돼요 릴리스 노트 초안도 써야 하고 베타 테스터 피드백도 한 번 더 받아야 해요" },
        Case { label: "독서 메모", prior: ["이번 달에 읽은 책 메모를 남기고 있어요", "첫 번째 책은 습관에 관한 책이었어요"], target: "핵심은 세 가지예요 첫째 작은 습관부터 시작하기 둘째 환경을 바꾸기 셋째 실패해도 바로 복구하기 그리고 저자가 강조한 건 정체성 기반 습관이었어요" },
        Case { label: "면접 준비", prior: ["다음 주 면접 준비를 하고 있어요", "회사 소개는 최근 뉴스 기준으로 외워야 할 것 같아요"], target: "예상 질문도 뽑아봤는데 자기소개 지원 동기 가장 힘들었던 경험 입사 후 목표 이렇게 네 개는 꼭 준비하기로 했어요" },
        Case { label: "이사 준비", prior: ["다음 달 이사 준비를 시작했어요", "짐은 주말마다 조금씩 싸고 있어요"], target: "이사 업체는 두 곳에서 견적 받기로 했고 인터넷 설치 신청도 미리 해야 돼요 주소 변경은 은행이랑 카드사 통신사 이렇게 세 곳에 해야 해요" },
        Case { label: "운동 계획", prior: ["이번 달 운동 계획을 세우고 있어요", "아침보다는 저녁에 하는 게 더 맞는 것 같아요"], target: "월요일은 하체 수요일은 상체 금요일은 유산소로 나누고 주말에는 스트레칭만 하려고요 식단은 단백질을 먼저 챙기는 걸로 해요" },
        Case { label: "분기 발표", prior: ["분기 발표 자료를 만들고 있어요", "슬라이드는 대략 열 장 정도로 생각하고 있어요"], target: "첫 장에는 목표 두 번째는 지난 분기 성과 세 번째는 지표 변화 그다음 이슈랑 해결 방안 마지막으로 다음 분기 계획을 넣으면 될 것 같아요" },
        Case { label: "월 예산", prior: ["가계부를 이번 달 기준으로 정리하고 있어요", "고정비는 대략 백만 원 정도 나가요"], target: "식비는 삼십만 원으로 줄이고 교통비는 오만 원 구독 서비스는 세 개 정리해서 이만 원 아끼기로 했어요" },
        Case { label: "영어 학습", prior: ["영어 공부 계획을 다시 세우고 있어요", "매일 하기는 무리라서 주 다섯 번으로 줄이려고요"], target: "월요일 화요일은 단어 목요일은 듣기 토요일은 회화 연습 일요일에는 한 주 복습만 하기로 했어요" },
        Case { label: "버그 리포트", prior: ["로그인 화면에서 문제가 생겼어요", "특정 기기에서만 재현이 돼요"], target: "재현 조건은 안드로이드 열두 버전이고 와이파이 상태에서만 발생해요 에러 코드는 사백십이이고 로그 파일도 첨부해야 해요" },
        Case { label: "고객 응대", prior: ["고객 문의 답변을 정리하고 있어요", "환불 문의가 제일 많아요"], target: "환불 요청은 영업일 기준 삼 일 안에 답변하고 배송 문의는 송장 번호를 먼저 확인하고 교환 문의는 사진을 받기로 했어요" },
        Case { label: "사내 행사", prior: ["다음 달 사내 행사 준비 중이에요", "장소는 본관 대강당으로 잠정 결정했어요"], target: "케이터링 업체 두 곳 견적 받아야 하고 현수막 제작 참석자 명단 확정이랑 영상 상영 테스트도 해야 돼요" },
        Case { label: "아이 방학", prior: ["아이 방학 계획을 짜고 있어요", "오전에는 학습 시간을 두고 오후에는 놀이를 넣으려고요"], target: "도서관 주 두 번 가기 수영 강습 등록하기 주말에는 가족 나들이 한 번 하기로 했어요" },
        Case { label: "된장찌개 레시피", prior: ["오늘 저녁 메뉴를 정하고 있어요", "된장찌개를 해보려고 해요"], target: "재료는 된장 두부 애호박 양파 청양고추 그리고 멸치 육수가 필요해요 순서는 육수부터 끓이고 된장을 풀고 마지막에 두부를 넣으면 돼요" },
        Case { label: "채용 공고", prior: ["채용 공고 초안을 쓰고 있어요", "직무는 프론트엔드 개발자고 경력 삼 년 이상이에요"], target: "필수 역량은 리액트랑 타입스크립트 우대 사항은 디자인 시스템 경험과 테스트 자동화 경험이에요 복리후생도 적어야 해요" },
        Case { label: "세금 신고", prior: ["종합소득세 신고 준비를 하고 있어요", "지난해 프리랜서 수입 자료를 모으는 중이에요"], target: "필요한 건 원천징수 영수증 경비 지출 증빙 국민연금 납부 내역이에요 홈택스에서 대부분 조회되는지 먼저 확인하려고요" },
        Case { label: "주간 보고", prior: ["이번 주 업무 보고를 정리하고 있어요", "개발 쪽 진행은 대체로 순조로워요"], target: "완료된 건은 로그인 개선과 결제 테스트예요 진행 중인 건은 검색 속도 개선이고 다음 주 계획은 알림 기능 설계예요 이슈는 서버 비용 증가 하나예요" },
        Case { label: "동아리 안건", prior: ["다음 달 동아리 모임 안건을 정리하고 있어요", "회비 정산이 아직 안 끝났어요"], target: "안건은 세 가지예요 첫째 여름 MT 장소 투표 둘째 신입 회원 모집 방법 셋째 다음 학기 발표 일정이에요" },
    ]
}

// ── app-faithful prompt assembly (embedded path) ──────────────────────────

fn language_directive(text: &str) -> Option<String> {
    if text.trim().chars().count() < 8 {
        return None;
    }
    whatlang::detect(text).map(|info| {
        format!(
            "Write your entire response in {} (the language of the text being processed), unless the task explicitly asks you to translate or to use another language. Do not mention, repeat, or include this instruction in your output.",
            info.lang().eng_name()
        )
    })
}

/// Builds the single user message for one target segment with `context` earlier segments.
fn build_full_prompt(context: &[&str], target: &str) -> String {
    let base = if context.is_empty() {
        STRUCTURE_RULES.to_string()
    } else {
        format!(
            "{}\n\nEarlier segments of the same recording (context only: do not output them, do not repeat their items):\n{}",
            STRUCTURE_RULES,
            context.join("\n")
        )
    };
    let system = match language_directive(target) {
        Some(dir) => format!("{}\n\n{}", dir, base),
        None => base,
    };
    format!("{}\n\nSegment to structure:\n{}", system, target)
}

fn models_dir() -> PathBuf {
    let appdata = std::env::var("APPDATA").expect("APPDATA not set");
    PathBuf::from(appdata).join("com.dictus.desktop").join("models")
}

struct Outcome {
    output: String,
    gen_tokens: usize,
    total_ms: u128,
    hit_cap: bool,
}

fn generate(backend: &LlamaBackend, model: &LlamaModel, user_msg: &str) -> Outcome {
    let started = Instant::now();
    let n_threads = (std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4) as i32)
        / 2;
    let ctx_params = LlamaContextParams::default()
        .with_n_ctx(Some(NonZeroU32::new(2048).unwrap()))
        .with_n_threads(n_threads);
    let mut ctx = model.new_context(backend, ctx_params).expect("ctx");

    let formatted = match model.chat_template(None) {
        Ok(tmpl) => {
            let messages =
                vec![LlamaChatMessage::new("user".to_string(), user_msg.to_string()).unwrap()];
            model.apply_chat_template(&tmpl, &messages, true).unwrap()
        }
        Err(_) => user_msg.to_string(),
    };

    let tokens_list = model.str_to_token(&formatted, AddBos::Always).expect("tok");
    let prompt_tokens = tokens_list.len();
    let mut batch = LlamaBatch::new(2048, 1);
    for (i, token) in tokens_list.iter().enumerate() {
        batch
            .add(*token, i as i32, &[0], i == prompt_tokens - 1)
            .unwrap();
    }
    ctx.decode(&mut batch).unwrap();

    let mut sampler = LlamaSampler::chain_simple([
        LlamaSampler::penalties(64, 1.1, 0.0, 0.0),
        LlamaSampler::greedy(),
    ]);

    let max_tokens = 512usize;
    // Collect raw bytes: a Korean char can be split across tokens, so decode once at the end.
    let mut raw: Vec<u8> = Vec::new();
    let mut pos = prompt_tokens as i32;
    let mut n_generated = 0usize;
    let mut hit_cap = true;

    for _ in 0..max_tokens {
        let new_token = sampler.sample(&ctx, batch.n_tokens() - 1);
        sampler.accept(new_token);
        if model.is_eog_token(new_token) {
            hit_cap = false;
            break;
        }
        let token_bytes = model
            .token_to_piece_bytes(new_token, 64, false, None)
            .unwrap();
        raw.extend_from_slice(&token_bytes);
        n_generated += 1;
        batch.clear();
        batch.add(new_token, pos, &[0], true).unwrap();
        ctx.decode(&mut batch).unwrap();
        pos += 1;
    }

    Outcome {
        output: String::from_utf8_lossy(&raw).trim().to_string(),
        gen_tokens: n_generated,
        total_ms: started.elapsed().as_millis(),
        hit_cap,
    }
}

fn main() {
    let cases = cases();

    let backend = LlamaBackend::init().expect("backend");
    let model_file = std::env::var("MODEL_FILE").unwrap_or_else(|_| DEFAULT_MODEL_FILE.to_string());
    let path = models_dir().join(&model_file);
    if !path.exists() {
        eprintln!("Model not found: {}", path.display());
        std::process::exit(1);
    }
    eprintln!("Loading {} ...", model_file);
    let load_started = Instant::now();
    let params = LlamaModelParams::default().with_n_gpu_layers(u32::MAX);
    let model = LlamaModel::load_from_file(&backend, &path, &params).expect("load");
    eprintln!("Loaded in {} ms\n", load_started.elapsed().as_millis());

    println!("================ SMART MODE STRUCTURE — context 0 / 1 / 2 ================\n");

    for case in &cases {
        println!("######## CASE: {}", case.label);
        for k in [0usize, 1, 2] {
            let context: Vec<&str> = case.prior[2 - k..].to_vec();
            let full = build_full_prompt(&context, case.target);
            let out = generate(&backend, &model, &full);
            let flag = if out.hit_cap { "  ⚠ HIT CAP" } else { "" };
            println!("---- context={} {}", k, flag);
            println!("OUT: {}", out.output.replace('\n', "\n     "));
            println!("     [{} tok, {} ms]\n", out.gen_tokens, out.total_ms);
        }
    }
}
