//! Reducer — paritas penuh aksi mutating `useGameStore.ts` v2.1.0.
//!
//! `Reducer::apply(state, action, ctx) -> (GameState, Vec<Effect>)`.
//! Murni dan deterministik: "hari ini" dan "sekarang" dipasok lewat
//! `ActionContext` (core tidak pernah membaca jam sistem).
//!
//! Meliputi: Lantai 7 DLC opsional, Active Avatar & Relic Perks,
//! 3 Daily Micro-Quests (+15 XP auto-claim), Gamified Daily Review
//! (XP harian + pengisian Ramuan Ingatan), Weekly Streak Shield,
//! Pomodoro persisten, dan aturan anti-exploit v2.1.0.

use crate::camp::{
    get_week_start_date_key, is_valid_boss_floor_id, is_valid_topic_id, normalize_study_topic_id,
    StudySession, StudySessionSource, DEFAULT_WEEKLY_TARGET_HOURS, MAX_STUDY_SESSIONS,
    WEEKLY_BONUS_XP,
};
use crate::dates;
use crate::formulas::{
    calculate_level_from_xp, calculate_room_xp, compute_next_streak_with_shield,
    get_title_for_level, is_floor_unlocked_with_dlc, is_room_unlocked_with_dlc, BOSS_XP,
    TOWER_QUEST_XP,
};
use crate::lesson_engine::{
    compute_review_xp_rates, enqueue_chunk_review_items, get_lesson_chunk_by_id,
    schedule_review_item, LessonChunkProgress, LessonReviewItem, ReviewQueueEntry, ReviewRating,
    DAILY_QUEST_REVIEW_TARGET, DAILY_QUEST_REWARD_XP, MAX_REVIEW_MEMORY_POTIONS,
    REVIEW_CARDS_PER_POTION,
};
use crate::spellbook::{
    calculate_question_weight, calculate_room_crit_bonus_xp, can_complete_tower_quest,
    can_tick_tower_step, get_active_relic_effects, get_avatar_perk, get_initial_boss_potions,
    get_next_boss_variant_index, get_topic_content, get_total_boss_phases, get_tower_quest_by_id,
    get_tower_relic_id, normalize_avatar_id, recover_boss_after_faint, update_question_stat,
    DOJO_CORRECT_XP, DOJO_DAILY_XP_CAP, ECHO_BONUS_XP, SPELLBOOK_FLOORS,
};
use crate::state::{
    create_default_boss_progress_for_floor, create_initial_boss_progress_map, import_save_json,
    BossProgressState, DailyQuestId, DailyQuestsState, GameState, LearningMode, PerformanceMode,
    PomodoroMode, PomodoroStatus, ReadingFontMode,
};
use dungeon_data::roadmap::{floor as roadmap_floor, normalize_tower_quest_id};

/// Konteks pemanggilan: tanggal lokal hari ini + waktu ISO sekarang.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionContext {
    /// Kunci tanggal lokal `YYYY-MM-DD`.
    pub today_key: String,
    /// Stempel waktu ISO 8601 (untuk `createdAt`/`issuedAt`/`exportedAt`).
    pub now_iso: String,
}

/// Semua aksi yang mengubah state persisten (v2.1.0 — tanpa AI Mentor,
/// tanpa aksi usang `ToggleTowerQuest`).
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    StartAdventure {
        name: String,
        avatar_id: String,
    },
    ContinueAdventure,
    /// Memperbarui nama petualang (≤28 karakter) dan kelas avatar (mendukung alias legacy).
    UpdateProfile {
        name: String,
        avatar_id: String,
    },
    /// Pilih lantai aktif (Lantai 1–5 & 7 DLC jika terbuka; Lantai 6 selalu bisa dipilih).
    SelectFloor {
        floor_id: u32,
    },
    /// Pindah penanda node aktif satu lantai.
    SetActiveNode {
        floor_id: u32,
        node_id: String,
    },
    SetEvidenceNote {
        topic_id: String,
        note: String,
    },
    RecordQuizAttempt {
        topic_id: String,
        score_percent: i64,
    },
    RecordQuestionAnswer {
        question_id: String,
        is_correct: bool,
    },
    AwardDojoAnswerXp {
        question_id: String,
        is_correct: bool,
    },
    DefeatRoom {
        topic_id: String,
        correct_quiz_answers: i64,
        quiz_score_percent: Option<i64>,
        echo_correct: bool,
    },
    /// Menerapkan perk Ramuan Ingatan avatar (Tinker) & relik satu kali saat
    /// memasuki pertarungan boss baru (`cleared_phases.is_empty() && !perks_applied`).
    ApplyBossPerksIfFresh {
        floor_id: u32,
    },
    UseBossPotion {
        floor_id: u32,
    },
    AdvanceBossPhaseVariant {
        floor_id: u32,
        phase: u32,
    },
    CompleteBossPhase {
        floor_id: u32,
        phase: u32,
    },
    FaintBossFight {
        floor_id: u32,
    },
    ResetBossFightProgress {
        floor_id: Option<u32>,
    },
    DefeatBoss {
        floor_id: u32,
    },
    ToggleTowerStep {
        quest_id: String,
        step_id: String,
    },
    SetSpecialization {
        specialization: Option<String>,
    },
    CompleteTowerQuest {
        quest_id: String,
    },
    SetReflectionAnswer {
        prompt_id: String,
        answer: String,
    },
    IssueCertificate,
    LogStudySession {
        session_id: String,
        created_at_ms: i64,
        topic_id: String,
        duration_minutes: i64,
        date: String,
        note: Option<String>,
        source: StudySessionSource,
    },
    DeleteStudySession {
        session_id: String,
    },
    SetWeeklyTargetHours {
        hours: f64,
    },
    StartPomodoro {
        mode: PomodoroMode,
        topic_id: String,
        target_minutes: u32,
        now_ms: i64,
    },
    PausePomodoro {
        elapsed_seconds: u32,
    },
    ResetPomodoro,
    CompletePomodoroSession {
        elapsed_seconds: u32,
    },
    ToggleSound,
    SetSfxVolume {
        volume: f64,
    },
    ToggleMusic,
    SetMusicEnabled {
        enabled: bool,
    },
    SetMusicVolume {
        volume: f64,
    },
    ToggleReduceMotion,
    SetPerformanceMode(PerformanceMode),
    SetReadingFont(ReadingFontMode),
    SetCrtScanlines(bool),
    SetUnlockedDlcPreview(bool),
    /// Mengubah mode kedalaman materi belajar (`Beginner` / `Standard` / `Expert`).
    SetLearningMode {
        mode: LearningMode,
    },
    RecordChunkPracticeAttempt {
        chunk_id: String,
        activity_id: String,
        is_correct: bool,
        revealed_after_two_tries: bool,
        total_practice_ids: Option<Vec<String>>,
    },
    CompleteLessonChunk {
        chunk_id: String,
        review_items: Vec<LessonReviewItem>,
    },
    SetChunkSummary {
        chunk_id: String,
        summary: String,
    },
    ToggleChunkRealTaskDone {
        chunk_id: String,
        done: Option<bool>,
    },
    GradeReviewItem {
        item_id: String,
        rating: ReviewRating,
    },
    SetIntervalScale {
        scale: f64,
    },
    ResetProgress,
    ImportSave {
        raw_json: String,
    },
}

/// Hasil samping aksi yang perlu diketahui aplikasi.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// State berubah — simpan ke penyimpanan.
    Persist,
    /// Naik level (aplikasi menampilkan modal level-up).
    LevelUp {
        old_level: i64,
        new_level: i64,
        new_title: String,
    },
    /// Satu Daily Micro-Quest selesai & hadiah +15 XP otomatis diklaim.
    DailyQuestClaimed {
        quest_id: DailyQuestId,
        xp_gained: i64,
    },
    /// 10 kartu jatuh tempo Ulasan Harian mengisi +1 Ramuan Ingatan (maks 5).
    ReviewPotionRefilled {
        total_potions: u32,
    },
    /// Perisai Streak Mingguan menyelamatkan streak yang sempat terlewat.
    StreakShieldConsumed {
        week_key: String,
        preserved_streak: i64,
    },
    RoomDefeated {
        xp_gained: i64,
        base_xp_gained: i64,
        bonus_xp_gained: i64,
        echo_xp_gained: i64,
        unlocked_spell_id: Option<String>,
        newly_unlocked_ids: Vec<String>,
        new_level: i64,
    },
    BossDefeated {
        xp_gained: i64,
        new_level: i64,
    },
    TowerQuestCompleted {
        xp_gained: i64,
        relic_name: Option<String>,
        relic_id: Option<String>,
        new_level: i64,
    },
    /// Dipertahankan untuk kompatibilitas pencocokan pola UI.
    TowerQuestToggled {
        xp_gained: i64,
        new_level: i64,
    },
    DojoAnswer {
        xp_awarded: i64,
        daily_total: i64,
        new_weight: i64,
        new_level: i64,
    },
    QuestionAnswered {
        question_id: String,
        seen: u32,
        wrong: u32,
        correct_streak: u32,
    },
    StudySessionLogged {
        session_id: String,
        bonus_xp_awarded: i64,
        new_level: i64,
    },
    PomodoroCompleted {
        minutes_logged: i64,
        session_id: Option<String>,
        bonus_xp_awarded: i64,
    },
    WeeklyTargetUpdated {
        bonus_xp_awarded: i64,
        new_level: i64,
    },
    ReviewGraded {
        item_id: String,
        box_: u8,
        due: String,
        was_due: bool,
        xp_awarded: i64,
    },
    ChunkCompletionDenied {
        chunk_id: String,
    },
    CertificateIssued {
        issued_at: String,
        already_issued: bool,
    },
    BossPotionUsed {
        floor_id: u32,
        potions_left: u32,
        review_potions_left: u32,
        used_review_potion: bool,
    },
    BossPotionDenied {
        floor_id: u32,
    },
    BossVariantAdvanced {
        floor_id: u32,
        phase: u32,
        variant_index: u8,
    },
    TowerStepToggled {
        quest_id: String,
        step_id: String,
        ticked: bool,
    },
    TowerStepDenied {
        quest_id: String,
        step_id: String,
    },
    ImportSucceeded,
    ImportFailed {
        message: String,
    },
}

#[derive(Debug, Clone, Copy)]
enum DailyQuestEvent {
    ChunkCompleted,
    DueCardReviewed,
    BattleOrDojoCompleted,
}

fn level_up_effect(old_xp: i64, new_xp: i64, effects: &mut Vec<Effect>) -> (bool, i64) {
    let old_level = calculate_level_from_xp(old_xp);
    let new_level = calculate_level_from_xp(new_xp);
    if new_level > old_level {
        effects.push(Effect::LevelUp {
            old_level,
            new_level,
            new_title: get_title_for_level(new_level).to_string(),
        });
        (true, new_level)
    } else {
        (false, new_level)
    }
}

fn apply_streak_with_shield(state: &mut GameState, today_key: &str, effects: &mut Vec<Effect>) {
    let relic_effects = get_active_relic_effects(&state.relics);
    let res = compute_next_streak_with_shield(
        state.streak,
        state.last_active_date.as_deref(),
        today_key,
        state.streak_shield.last_used_week.as_deref(),
        relic_effects.streak_shield_enabled,
    );
    state.streak = res.streak;
    state.last_active_date = Some(res.last_active_date);
    if res.shield_consumed {
        if let Some(week_key) = res.last_used_week {
            state.streak_shield.last_used_week = Some(week_key.clone());
            effects.push(Effect::StreakShieldConsumed {
                week_key,
                preserved_streak: res.streak,
            });
        }
    }
}

/// Memajukan Daily Micro-Quest untuk `today_key`, otomatis mengklaim +15 XP
/// jika baru terpenuhi, dan mengembalikan jumlah XP quest yang baru diklaim.
fn advance_daily_quest(
    state: &mut GameState,
    today_key: &str,
    event: DailyQuestEvent,
    effects: &mut Vec<Effect>,
) -> i64 {
    if state.daily_quests.date != today_key {
        state.daily_quests = DailyQuestsState {
            date: today_key.to_string(),
            chunk_done: false,
            review_count: 0,
            battle_done: false,
            claimed_ids: Vec::new(),
        };
    }

    let claim_candidate: Option<DailyQuestId> = match event {
        DailyQuestEvent::ChunkCompleted => {
            state.daily_quests.chunk_done = true;
            Some(DailyQuestId::Chunk)
        }
        DailyQuestEvent::DueCardReviewed => {
            state.daily_quests.review_count = (state.daily_quests.review_count + 1).min(500);
            if state.daily_quests.review_count >= DAILY_QUEST_REVIEW_TARGET {
                Some(DailyQuestId::Review)
            } else {
                None
            }
        }
        DailyQuestEvent::BattleOrDojoCompleted => {
            state.daily_quests.battle_done = true;
            Some(DailyQuestId::Battle)
        }
    };

    if let Some(quest_id) = claim_candidate {
        if !state.daily_quests.claimed_ids.contains(&quest_id) {
            state.daily_quests.claimed_ids.push(quest_id);
            state.xp += DAILY_QUEST_REWARD_XP;
            effects.push(Effect::DailyQuestClaimed {
                quest_id,
                xp_gained: DAILY_QUEST_REWARD_XP,
            });
            return DAILY_QUEST_REWARD_XP;
        }
    }
    0
}

fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn push_if_absent(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|x| x == item) {
        list.push(item.to_string());
    }
}

/// Mencatat satu sesi belajar + memeriksa bonus XP mingguan anti-exploit
/// (hanya untuk minggu berjalan dan `0 <= diff_days(date_key, today) <= 6`)
/// + memperbarui streak dengan perisai bila `date_key == today`.
#[allow(clippy::too_many_arguments)]
fn record_study_session_internal(
    state: &mut GameState,
    today: &str,
    session_id: String,
    created_at_ms: i64,
    topic_id: String,
    duration_minutes: i64,
    date: String,
    note: Option<String>,
    source: StudySessionSource,
    effects: &mut Vec<Effect>,
) -> (String, i64, i64) {
    let clean_id = {
        let clipped = truncate_chars(session_id.trim(), 100);
        if clipped.is_empty() {
            format!("ses-{today}-{created_at_ms}")
        } else {
            clipped
        }
    };
    let duration = duration_minutes.clamp(1, 1440);
    let date_key = if date.trim().is_empty() {
        today.to_string()
    } else {
        date.trim().to_string()
    };
    let safe_topic_id = normalize_study_topic_id(&topic_id).unwrap_or_else(|| "topic-1".to_string());
    let clean_note = note
        .as_deref()
        .map(|s| truncate_chars(s.trim(), 500))
        .filter(|s| !s.is_empty());

    let session = StudySession {
        id: clean_id.clone(),
        topic_id: safe_topic_id,
        duration_minutes: duration as f64,
        date: date_key.clone(),
        note: clean_note,
        source,
        created_at: created_at_ms,
    };

    let mut next_sessions = Vec::with_capacity((state.study_sessions.len() + 1).min(MAX_STUDY_SESSIONS));
    next_sessions.push(session);
    for existing in &state.study_sessions {
        if existing.id != clean_id && next_sessions.len() < MAX_STUDY_SESSIONS {
            next_sessions.push(existing.clone());
        }
    }

    let current_week_key = get_week_start_date_key(today, today);
    let session_week_key = get_week_start_date_key(&date_key, today);
    let day_diff = dates::diff_days(&date_key, today);
    // Anti-exploit v2.1.0: bonus mingguan HANYA jika minggu berjalan & 0 <= diff_days <= 6.
    let eligible_for_bonus =
        session_week_key == current_week_key && day_diff.is_some_and(|d| (0..=6).contains(&d));

    let week_minutes: f64 = next_sessions
        .iter()
        .filter(|s| get_week_start_date_key(&s.date, today) == session_week_key)
        .map(|s| s.duration_minutes)
        .sum();
    let week_hours = week_minutes / 60.0;
    let already_claimed = state
        .claimed_weekly_bonus_weeks
        .contains(&session_week_key);
    let meets_target = week_hours >= state.weekly_target_hours;
    let bonus_xp_awarded = if eligible_for_bonus && !already_claimed && meets_target {
        WEEKLY_BONUS_XP
    } else {
        0
    };
    if bonus_xp_awarded > 0 {
        state.claimed_weekly_bonus_weeks.push(session_week_key);
    }

    let old_xp = state.xp;
    state.xp += bonus_xp_awarded;
    state.study_sessions = next_sessions;
    if date_key == today {
        apply_streak_with_shield(state, today, effects);
    }
    let (_, new_level) = level_up_effect(old_xp, state.xp, effects);
    (clean_id, bonus_xp_awarded, new_level)
}

/// Reducer murni game.
pub struct Reducer;

impl Reducer {
    pub fn apply(
        mut state: GameState,
        action: Action,
        ctx: &ActionContext,
    ) -> (GameState, Vec<Effect>) {
        let today = ctx.today_key.as_str();
        let mut effects: Vec<Effect> = Vec::new();

        match action {
            Action::StartAdventure { name, avatar_id } => {
                let clean_name = {
                    let t = truncate_chars(name.trim(), 28);
                    if t.is_empty() {
                        "Petualang Tensor".to_string()
                    } else {
                        t
                    }
                };
                state.has_started = true;
                state.player_name = clean_name;
                state.avatar_id = normalize_avatar_id(&avatar_id).to_string();
                effects.push(Effect::Persist);
            }
            Action::ContinueAdventure => {
                state.has_started = true;
                effects.push(Effect::Persist);
            }
            Action::UpdateProfile { name, avatar_id } => {
                let clean_name = {
                    let t = truncate_chars(name.trim(), 28);
                    if t.is_empty() {
                        "Petualang Tensor".to_string()
                    } else {
                        t
                    }
                };
                state.player_name = clean_name;
                state.avatar_id = normalize_avatar_id(&avatar_id).to_string();
                effects.push(Effect::Persist);
            }
            Action::SelectFloor { floor_id } => {
                if floor_id == 6
                    || is_floor_unlocked_with_dlc(
                        floor_id,
                        &state.defeated_bosses,
                        state.unlocked_dlc_preview,
                    )
                {
                    state.active_floor_id = floor_id;
                    effects.push(Effect::Persist);
                }
            }
            Action::SetActiveNode { floor_id, node_id } => {
                state.active_node_by_floor.insert(floor_id, node_id);
                effects.push(Effect::Persist);
            }
            Action::SetEvidenceNote { topic_id, note } => {
                let safe_note = truncate_chars(&note, 300);
                if let Some(canonical_q) = normalize_tower_quest_id(&topic_id) {
                    state
                        .evidence_notes
                        .insert(canonical_q.to_string(), safe_note);
                } else {
                    // Menulis kunci ganda: "21" <-> "topic-21" (mencakup 1..=34).
                    let mut keys = vec![topic_id.clone()];
                    if let Some(num_str) = topic_id.strip_prefix("topic-") {
                        if !num_str.is_empty() && num_str.bytes().all(|b| b.is_ascii_digit()) {
                            keys.push(num_str.to_string());
                        }
                    } else if !topic_id.is_empty()
                        && topic_id.bytes().all(|b| b.is_ascii_digit())
                    {
                        keys.push(format!("topic-{topic_id}"));
                    }
                    for k in keys {
                        state.evidence_notes.insert(k, safe_note.clone());
                    }
                }
                effects.push(Effect::Persist);
            }
            Action::RecordQuizAttempt {
                topic_id,
                score_percent,
            } => {
                let clamped = score_percent.clamp(0, 100);
                let prev_best = state
                    .best_score_by_topic
                    .get(&topic_id)
                    .copied()
                    .or_else(|| state.quiz_best_scores.get(&topic_id).copied());
                let next_best = match prev_best {
                    Some(p) => p.max(clamped),
                    None => clamped,
                };
                state
                    .quiz_best_scores
                    .insert(topic_id.clone(), next_best);
                state.best_score_by_topic.insert(topic_id, next_best);
                effects.push(Effect::Persist);
            }
            Action::RecordQuestionAnswer {
                question_id,
                is_correct,
            } => {
                let prev = state.question_stats.get(&question_id).copied();
                let next_stat = update_question_stat(prev.as_ref(), is_correct);
                state.question_stats.insert(question_id.clone(), next_stat);
                effects.push(Effect::Persist);
                effects.push(Effect::QuestionAnswered {
                    question_id,
                    seen: next_stat.seen,
                    wrong: next_stat.wrong,
                    correct_streak: next_stat.correct_streak,
                });
            }
            Action::AwardDojoAnswerXp {
                question_id,
                is_correct,
            } => {
                let prev = state.question_stats.get(&question_id).copied();
                let next_stat = update_question_stat(prev.as_ref(), is_correct);
                let new_weight = calculate_question_weight(Some(&next_stat));
                let current_daily = if state.dojo_daily_xp.date == today {
                    state.dojo_daily_xp.xp
                } else {
                    0
                };
                let mut xp_awarded = 0i64;
                if is_correct && current_daily < DOJO_DAILY_XP_CAP {
                    xp_awarded = DOJO_CORRECT_XP.min(DOJO_DAILY_XP_CAP - current_daily);
                }
                let next_daily_total = current_daily + xp_awarded;
                let old_xp = state.xp;
                state.xp += xp_awarded;
                state.question_stats.insert(question_id, next_stat);
                state.dojo_daily_xp.date = today.to_string();
                state.dojo_daily_xp.xp = next_daily_total;

                let quest_xp = if is_correct {
                    advance_daily_quest(
                        &mut state,
                        today,
                        DailyQuestEvent::BattleOrDojoCompleted,
                        &mut effects,
                    )
                } else {
                    0
                };
                if xp_awarded + quest_xp > 0 {
                    apply_streak_with_shield(&mut state, today, &mut effects);
                }

                let (_, new_level) = level_up_effect(old_xp, state.xp, &mut effects);
                effects.push(Effect::Persist);
                effects.push(Effect::DojoAnswer {
                    xp_awarded,
                    daily_total: next_daily_total,
                    new_weight,
                    new_level,
                });
            }
            Action::DefeatRoom {
                topic_id,
                correct_quiz_answers,
                quiz_score_percent,
                echo_correct,
            } => {
                let found = SPELLBOOK_FLOORS.into_iter().find_map(|f_id| {
                    let f = roadmap_floor(f_id)?;
                    let t = f.topics.iter().find(|t| t.id == topic_id)?;
                    Some((f.clone(), t.clone()))
                });
                let Some((floor, topic)) = found else {
                    effects.push(Effect::RoomDefeated {
                        xp_gained: 0,
                        base_xp_gained: 0,
                        bonus_xp_gained: 0,
                        echo_xp_gained: 0,
                        unlocked_spell_id: None,
                        newly_unlocked_ids: Vec::new(),
                        new_level: calculate_level_from_xp(state.xp),
                    });
                    return (state, effects);
                };
                let already_completed = state.completed_rooms.contains(&topic_id);
                let already_claimed_bonus = state.quiz_bonus_claimed_rooms.contains(&topic_id);
                let already_claimed_echo = state.echo_bonus_claimed_rooms.contains(&topic_id);

                let base_room_xp = calculate_room_xp(topic.weeks.min, topic.weeks.max);
                let base_xp_gained = if already_completed { 0 } else { base_room_xp };
                let bonus_xp_gained = if correct_quiz_answers > 0 {
                    calculate_room_crit_bonus_xp(base_room_xp, already_claimed_bonus)
                } else {
                    0
                };
                let echo_xp_gained = if echo_correct && !already_claimed_echo {
                    ECHO_BONUS_XP
                } else {
                    0
                };
                let xp_gained = base_xp_gained + bonus_xp_gained + echo_xp_gained;
                let old_xp = state.xp;
                state.xp += xp_gained;

                let mut next_completed_rooms = state.completed_rooms.clone();
                if !already_completed {
                    next_completed_rooms.push(topic_id.clone());
                }
                if correct_quiz_answers > 0 && !already_claimed_bonus {
                    state.quiz_bonus_claimed_rooms.push(topic_id.clone());
                }
                if echo_correct && !already_claimed_echo {
                    state.echo_bonus_claimed_rooms.push(topic_id.clone());
                }

                let unlocked_spell_id =
                    get_topic_content(&topic_id).map(|c| c.topic.spell.id.clone());
                if let Some(spell_id) = &unlocked_spell_id {
                    push_if_absent(&mut state.spells_unlocked, spell_id);
                }

                let prev_best = state
                    .best_score_by_topic
                    .get(&topic_id)
                    .copied()
                    .or_else(|| state.quiz_best_scores.get(&topic_id).copied());
                let next_best_score = quiz_score_percent.map(|q| {
                    let q = q.clamp(0, 100);
                    match prev_best {
                        Some(p) => p.max(q),
                        None => q,
                    }
                });
                if let Some(next_best) = next_best_score {
                    let mut merged = state.quiz_best_scores.clone();
                    merged.extend(state.best_score_by_topic.clone());
                    merged.insert(topic_id.clone(), next_best);
                    state.quiz_best_scores = merged.clone();
                    state.best_score_by_topic = merged;
                } else {
                    state.quiz_best_scores = state.best_score_by_topic.clone();
                }

                let dlc_preview = state.unlocked_dlc_preview;
                let mut newly_unlocked: Vec<String> = Vec::new();
                for t in &floor.topics {
                    let was = is_room_unlocked_with_dlc(
                        t,
                        &floor.topics,
                        &state.completed_rooms,
                        &state.defeated_bosses,
                        dlc_preview,
                    );
                    let now = is_room_unlocked_with_dlc(
                        t,
                        &floor.topics,
                        &next_completed_rooms,
                        &state.defeated_bosses,
                        dlc_preview,
                    );
                    if !was && now {
                        newly_unlocked.push(t.id.clone());
                    }
                }
                let boss_was_unlocked = floor
                    .topics
                    .iter()
                    .all(|t| state.completed_rooms.contains(&t.id));
                let boss_now_unlocked = floor
                    .topics
                    .iter()
                    .all(|t| next_completed_rooms.contains(&t.id));
                if !boss_was_unlocked && boss_now_unlocked {
                    newly_unlocked.push(floor.boss.id.clone());
                }

                if let Some(relic) = &topic.relic {
                    push_if_absent(&mut state.relics, &relic.id);
                }

                let next_target = floor.topics.iter().find(|t| {
                    !next_completed_rooms.contains(&t.id)
                        && is_room_unlocked_with_dlc(
                            t,
                            &floor.topics,
                            &next_completed_rooms,
                            &state.defeated_bosses,
                            dlc_preview,
                        )
                });
                let next_node_id = match next_target {
                    Some(t) => t.id.clone(),
                    None => {
                        if boss_now_unlocked {
                            floor.boss.id.clone()
                        } else {
                            topic_id.clone()
                        }
                    }
                };

                state.completed_rooms = next_completed_rooms;
                state.active_node_by_floor.insert(floor.id, next_node_id);

                apply_streak_with_shield(&mut state, today, &mut effects);
                advance_daily_quest(
                    &mut state,
                    today,
                    DailyQuestEvent::BattleOrDojoCompleted,
                    &mut effects,
                );
                let (_, new_level) = level_up_effect(old_xp, state.xp, &mut effects);
                effects.push(Effect::Persist);
                effects.push(Effect::RoomDefeated {
                    xp_gained,
                    base_xp_gained,
                    bonus_xp_gained,
                    echo_xp_gained,
                    unlocked_spell_id,
                    newly_unlocked_ids: newly_unlocked,
                    new_level,
                });
            }
            Action::ApplyBossPerksIfFresh { floor_id } => {
                if is_valid_boss_floor_id(floor_id) {
                    let fp = state
                        .boss_progress
                        .get(&floor_id)
                        .cloned()
                        .unwrap_or_else(|| create_default_boss_progress_for_floor(floor_id));
                    let already_applied = fp.perks_applied.unwrap_or(false);
                    if fp.cleared_phases.is_empty() && !already_applied {
                        let perk = get_avatar_perk(&state.avatar_id);
                        let relic_effects = get_active_relic_effects(&state.relics);
                        let boosted = get_initial_boss_potions(floor_id)
                            + perk.extra_boss_potions
                            + relic_effects.extra_memory_potions;
                        let mut next = fp;
                        next.potions = next.potions.max(boosted);
                        next.perks_applied = Some(true);
                        state.boss_progress.insert(floor_id, next);
                        effects.push(Effect::Persist);
                    }
                }
            }
            Action::UseBossPotion { floor_id } => {
                let fp = state
                    .boss_progress
                    .get(&floor_id)
                    .cloned()
                    .unwrap_or_else(|| create_default_boss_progress_for_floor(floor_id));
                if fp.potions > 0 {
                    let mut next = fp;
                    next.potions -= 1;
                    let potions_left = next.potions;
                    state.boss_progress.insert(floor_id, next);
                    effects.push(Effect::Persist);
                    effects.push(Effect::BossPotionUsed {
                        floor_id,
                        potions_left,
                        review_potions_left: state.review_memory_potions,
                        used_review_potion: false,
                    });
                } else if state.review_memory_potions > 0 {
                    state.review_memory_potions -= 1;
                    effects.push(Effect::Persist);
                    effects.push(Effect::BossPotionUsed {
                        floor_id,
                        potions_left: 0,
                        review_potions_left: state.review_memory_potions,
                        used_review_potion: true,
                    });
                } else {
                    effects.push(Effect::BossPotionDenied { floor_id });
                }
            }
            Action::AdvanceBossPhaseVariant { floor_id, phase } => {
                let fp = state
                    .boss_progress
                    .get(&floor_id)
                    .cloned()
                    .unwrap_or_else(|| create_default_boss_progress_for_floor(floor_id));
                let prev_idx = fp.last_variant_by_phase.get(&phase).copied();
                let next_idx = get_next_boss_variant_index(prev_idx);
                let mut next = fp;
                next.last_variant_by_phase.insert(phase, next_idx);
                state.boss_progress.insert(floor_id, next);
                effects.push(Effect::Persist);
                effects.push(Effect::BossVariantAdvanced {
                    floor_id,
                    phase,
                    variant_index: next_idx,
                });
            }
            Action::CompleteBossPhase { floor_id, phase } => {
                let fp = state
                    .boss_progress
                    .get(&floor_id)
                    .cloned()
                    .unwrap_or_else(|| create_default_boss_progress_for_floor(floor_id));
                if !fp.cleared_phases.contains(&phase) {
                    let mut next = fp;
                    next.cleared_phases.push(phase);
                    state.boss_progress.insert(floor_id, next);
                    effects.push(Effect::Persist);
                }
            }
            Action::FaintBossFight { floor_id } => {
                let fp = state
                    .boss_progress
                    .get(&floor_id)
                    .cloned()
                    .unwrap_or_else(|| create_default_boss_progress_for_floor(floor_id));
                let mut next = fp;
                next.cleared_phases = recover_boss_after_faint(&next.cleared_phases);
                state.boss_progress.insert(floor_id, next);
                effects.push(Effect::Persist);
            }
            Action::ResetBossFightProgress { floor_id } => {
                match floor_id {
                    Some(f) if is_valid_boss_floor_id(f) => {
                        state
                            .boss_progress
                            .insert(f, create_default_boss_progress_for_floor(f));
                    }
                    Some(_) => {}
                    None => {
                        state.boss_progress = create_initial_boss_progress_map();
                    }
                }
                effects.push(Effect::Persist);
            }
            Action::DefeatBoss { floor_id } => {
                let Some(floor) = roadmap_floor(floor_id) else {
                    effects.push(Effect::BossDefeated {
                        xp_gained: 0,
                        new_level: calculate_level_from_xp(state.xp),
                    });
                    return (state, effects);
                };
                let boss_id = floor.boss.id.clone();
                let already_defeated = state.defeated_bosses.contains(&boss_id);
                let xp_gained = if already_defeated { 0 } else { BOSS_XP };
                let old_xp = state.xp;
                state.xp += xp_gained;
                if !already_defeated {
                    state.defeated_bosses.push(boss_id);
                }
                push_if_absent(&mut state.badges, &floor.boss.badge.id);
                push_if_absent(&mut state.relics, &floor.boss.relic.id);
                if is_valid_boss_floor_id(floor_id) {
                    let fp = state
                        .boss_progress
                        .get(&floor_id)
                        .cloned()
                        .unwrap_or_else(|| create_default_boss_progress_for_floor(floor_id));
                    let total_phases = get_total_boss_phases(floor_id);
                    let mut next: BossProgressState = fp;
                    next.cleared_phases = (1..=total_phases as u32).collect();
                    state.boss_progress.insert(floor_id, next);
                }
                apply_streak_with_shield(&mut state, today, &mut effects);
                advance_daily_quest(
                    &mut state,
                    today,
                    DailyQuestEvent::BattleOrDojoCompleted,
                    &mut effects,
                );
                let (_, new_level) = level_up_effect(old_xp, state.xp, &mut effects);
                effects.push(Effect::Persist);
                effects.push(Effect::BossDefeated {
                    xp_gained,
                    new_level,
                });
            }
            Action::ToggleTowerStep { quest_id, step_id } => {
                let canonical_q = normalize_tower_quest_id(&quest_id)
                    .map(str::to_string)
                    .unwrap_or_else(|| quest_id.clone());
                let denied = |effects: &mut Vec<Effect>| {
                    effects.push(Effect::TowerStepDenied {
                        quest_id: canonical_q.clone(),
                        step_id: step_id.clone(),
                    });
                };
                if state.tower_completed.contains(&canonical_q) {
                    denied(&mut effects);
                    return (state, effects);
                }
                let Some(quest) = get_tower_quest_by_id(&canonical_q) else {
                    denied(&mut effects);
                    return (state, effects);
                };
                if !quest.steps.iter().any(|s| s.id == step_id) {
                    denied(&mut effects);
                    return (state, effects);
                }
                let current = state
                    .tower_steps
                    .get(&canonical_q)
                    .and_then(|m| m.get(&step_id))
                    .copied()
                    .unwrap_or(false);
                if !current
                    && !can_tick_tower_step(&canonical_q, &step_id, state.specialization.as_deref())
                {
                    denied(&mut effects);
                    return (state, effects);
                }
                let entry = state.tower_steps.entry(canonical_q.clone()).or_default();
                if current {
                    entry.remove(&step_id);
                } else {
                    entry.insert(step_id.clone(), true);
                }
                effects.push(Effect::Persist);
                effects.push(Effect::TowerStepToggled {
                    quest_id: canonical_q,
                    step_id,
                    ticked: !current,
                });
            }
            Action::SetSpecialization { specialization } => {
                let clean = specialization
                    .as_deref()
                    .map(|s| truncate_chars(s.trim(), 120))
                    .filter(|s| !s.is_empty());
                if clean.is_none()
                    && !state.tower_completed.contains(&"m6".to_string())
                    && state
                        .tower_steps
                        .get("m6")
                        .and_then(|m| m.get("m6s3"))
                        .copied()
                        .unwrap_or(false)
                {
                    if let Some(m6) = state.tower_steps.get_mut("m6") {
                        m6.remove("m6s3");
                    }
                }
                state.specialization = clean;
                effects.push(Effect::Persist);
            }
            Action::CompleteTowerQuest { quest_id } => {
                let canonical_q = normalize_tower_quest_id(&quest_id)
                    .map(str::to_string)
                    .unwrap_or(quest_id);
                let Some(quest) = get_tower_quest_by_id(&canonical_q) else {
                    effects.push(Effect::TowerQuestCompleted {
                        xp_gained: 0,
                        relic_name: None,
                        relic_id: None,
                        new_level: calculate_level_from_xp(state.xp),
                    });
                    return (state, effects);
                };
                if !can_complete_tower_quest(
                    &canonical_q,
                    &state.tower_steps,
                    &state.tower_completed,
                    state.specialization.as_deref(),
                ) {
                    effects.push(Effect::TowerQuestCompleted {
                        xp_gained: 0,
                        relic_name: None,
                        relic_id: None,
                        new_level: calculate_level_from_xp(state.xp),
                    });
                    return (state, effects);
                }
                let xp_gained = if quest.xp == 0 {
                    TOWER_QUEST_XP
                } else {
                    quest.xp as i64
                };
                let old_xp = state.xp;
                state.xp += xp_gained;
                let relic_id = get_tower_relic_id(&quest.id);
                push_if_absent(&mut state.relics, &relic_id);
                push_if_absent(&mut state.tower_completed, &quest.id);
                push_if_absent(&mut state.completed_tower_quests, &quest.id);
                apply_streak_with_shield(&mut state, today, &mut effects);
                let (_, new_level) = level_up_effect(old_xp, state.xp, &mut effects);
                effects.push(Effect::Persist);
                effects.push(Effect::TowerQuestCompleted {
                    xp_gained,
                    relic_name: Some(quest.relic.clone()),
                    relic_id: Some(relic_id),
                    new_level,
                });
            }
            Action::SetReflectionAnswer { prompt_id, answer } => {
                let safe = truncate_chars(&answer, 500);
                state.reflections.insert(prompt_id, safe);
                effects.push(Effect::Persist);
            }
            Action::IssueCertificate => {
                if let Some(existing) = state.certificate_issued_at.clone() {
                    effects.push(Effect::CertificateIssued {
                        issued_at: existing,
                        already_issued: true,
                    });
                } else {
                    let now_iso = truncate_chars(ctx.now_iso.trim(), 64);
                    state.certificate_issued_at = Some(now_iso.clone());
                    effects.push(Effect::Persist);
                    effects.push(Effect::CertificateIssued {
                        issued_at: now_iso,
                        already_issued: false,
                    });
                }
            }
            Action::LogStudySession {
                session_id,
                created_at_ms,
                topic_id,
                duration_minutes,
                date,
                note,
                source,
            } => {
                let (clean_id, bonus_xp_awarded, new_level) = record_study_session_internal(
                    &mut state,
                    today,
                    session_id,
                    created_at_ms,
                    topic_id,
                    duration_minutes,
                    date,
                    note,
                    source,
                    &mut effects,
                );
                effects.push(Effect::Persist);
                effects.push(Effect::StudySessionLogged {
                    session_id: clean_id,
                    bonus_xp_awarded,
                    new_level,
                });
            }
            Action::DeleteStudySession { session_id } => {
                let before = state.study_sessions.len();
                state.study_sessions.retain(|s| s.id != session_id);
                if state.study_sessions.len() != before {
                    effects.push(Effect::Persist);
                }
            }
            Action::SetWeeklyTargetHours { hours } => {
                // Anti-exploit v2.1.0: mengubah target jam TIDAK pernah memberi bonus XP retroaktif.
                let safe_hours = if hours.is_finite() {
                    ((hours * 10.0).round() / 10.0).clamp(1.0, 60.0)
                } else {
                    DEFAULT_WEEKLY_TARGET_HOURS
                };
                state.weekly_target_hours = safe_hours;
                let new_level = calculate_level_from_xp(state.xp);
                effects.push(Effect::Persist);
                effects.push(Effect::WeeklyTargetUpdated {
                    bonus_xp_awarded: 0,
                    new_level,
                });
            }
            Action::StartPomodoro {
                mode,
                topic_id,
                target_minutes,
                now_ms,
            } => {
                let safe_topic = if is_valid_topic_id(topic_id.trim()) {
                    topic_id.trim().to_string()
                } else if is_valid_topic_id(&state.pomodoro.topic_id) {
                    state.pomodoro.topic_id.clone()
                } else {
                    "topic-1".to_string()
                };
                let safe_target = target_minutes.clamp(5, 60);
                let resuming_same_mode =
                    state.pomodoro.status == PomodoroStatus::Paused && state.pomodoro.mode == mode;
                state.pomodoro.status = PomodoroStatus::Running;
                state.pomodoro.mode = mode;
                state.pomodoro.topic_id = safe_topic;
                state.pomodoro.target_minutes = safe_target;
                state.pomodoro.started_at = Some(now_ms.max(1));
                if !resuming_same_mode {
                    state.pomodoro.elapsed_seconds = 0;
                }
                effects.push(Effect::Persist);
            }
            Action::PausePomodoro { elapsed_seconds } => {
                state.pomodoro.status = PomodoroStatus::Paused;
                state.pomodoro.started_at = None;
                state.pomodoro.elapsed_seconds = elapsed_seconds.min(10_800);
                effects.push(Effect::Persist);
            }
            Action::ResetPomodoro => {
                state.pomodoro.status = PomodoroStatus::Idle;
                state.pomodoro.started_at = None;
                state.pomodoro.elapsed_seconds = 0;
                effects.push(Effect::Persist);
            }
            Action::CompletePomodoroSession { elapsed_seconds } => {
                let safe_elapsed = elapsed_seconds.min(10_800);
                let was_focus = state.pomodoro.mode == PomodoroMode::Focus;
                let minutes_logged = (safe_elapsed / 60).min(state.pomodoro.target_minutes) as i64;
                let topic_id = state.pomodoro.topic_id.clone();
                let created_at_ms =
                    state.pomodoro.started_at.unwrap_or(0) + (safe_elapsed as i64) * 1000;

                state.pomodoro.status = PomodoroStatus::Idle;
                state.pomodoro.started_at = None;
                state.pomodoro.elapsed_seconds = 0;

                let mut logged_id: Option<String> = None;
                let mut bonus_xp_awarded = 0i64;
                if was_focus && minutes_logged >= 1 {
                    let generated_id = format!(
                        "pomo-{}-{}-{}",
                        today,
                        created_at_ms,
                        state.study_sessions.len() + 1
                    );
                    let (clean_id, bonus, new_level) = record_study_session_internal(
                        &mut state,
                        today,
                        generated_id,
                        created_at_ms,
                        topic_id,
                        minutes_logged,
                        today.to_string(),
                        Some(format!("Sesi Pomodoro ({minutes_logged} menit)")),
                        StudySessionSource::Pomodoro,
                        &mut effects,
                    );
                    logged_id = Some(clean_id.clone());
                    bonus_xp_awarded = bonus;
                    effects.push(Effect::StudySessionLogged {
                        session_id: clean_id,
                        bonus_xp_awarded: bonus,
                        new_level,
                    });
                }
                effects.push(Effect::Persist);
                effects.push(Effect::PomodoroCompleted {
                    minutes_logged: if was_focus { minutes_logged } else { 0 },
                    session_id: logged_id,
                    bonus_xp_awarded,
                });
            }
            Action::ToggleSound => {
                state.sound_enabled = !state.sound_enabled;
                effects.push(Effect::Persist);
            }
            Action::SetSfxVolume { volume } => {
                state.sfx_volume = if volume.is_finite() {
                    ((volume * 100.0).round() / 100.0).clamp(0.0, 1.0)
                } else {
                    0.75
                };
                effects.push(Effect::Persist);
            }
            Action::ToggleMusic => {
                state.music_enabled = !state.music_enabled;
                effects.push(Effect::Persist);
            }
            Action::SetMusicEnabled { enabled } => {
                state.music_enabled = enabled;
                effects.push(Effect::Persist);
            }
            Action::SetMusicVolume { volume } => {
                state.music_volume = if volume.is_finite() {
                    ((volume * 100.0).round() / 100.0).clamp(0.0, 1.0)
                } else {
                    0.35
                };
                effects.push(Effect::Persist);
            }
            Action::ToggleReduceMotion => {
                state.reduce_motion = !state.reduce_motion;
                effects.push(Effect::Persist);
            }
            Action::SetPerformanceMode(mode) => {
                state.performance_mode = mode;
                effects.push(Effect::Persist);
            }
            Action::SetReadingFont(font) => {
                state.reading_font = font;
                effects.push(Effect::Persist);
            }
            Action::SetCrtScanlines(enabled) => {
                state.crt_scanlines = enabled;
                effects.push(Effect::Persist);
            }
            Action::SetUnlockedDlcPreview(enabled) => {
                state.unlocked_dlc_preview = enabled;
                effects.push(Effect::Persist);
            }
            Action::SetLearningMode { mode } => {
                state.learning_mode = mode;
                effects.push(Effect::Persist);
            }
            Action::RecordChunkPracticeAttempt {
                chunk_id,
                activity_id,
                is_correct,
                revealed_after_two_tries,
                total_practice_ids,
            } => {
                let prev = state
                    .lesson_progress
                    .get(&chunk_id)
                    .cloned()
                    .unwrap_or_default();
                let mut attempted = prev.attempted_activities.clone();
                // Anti-spam v2.1.0: aktivitas hanya dicatat selesai jika benar ATAU dibuka setelah 2× salah.
                if (is_correct || revealed_after_two_tries) && !attempted.contains(&activity_id) {
                    attempted.push(activity_id);
                }
                let found_chunk = get_lesson_chunk_by_id(&chunk_id);
                let mut all_completed = prev.done;
                if let Some(ids) = &total_practice_ids {
                    if !ids.is_empty() {
                        all_completed =
                            prev.done || ids.iter().all(|id| attempted.contains(id));
                    }
                } else if let Some(chunk) = found_chunk {
                    all_completed = prev.done
                        || chunk
                            .practice
                            .iter()
                            .all(|act| attempted.contains(&act.id().to_string()));
                }
                if all_completed {
                    enqueue_chunk_review_items(&mut state.review_queue, &chunk_id, today);
                }
                state.lesson_progress.insert(
                    chunk_id,
                    LessonChunkProgress {
                        done: all_completed,
                        attempts: prev.attempts + 1,
                        attempted_activities: attempted,
                    },
                );
                if !prev.done && all_completed {
                    let old_xp = state.xp;
                    advance_daily_quest(
                        &mut state,
                        today,
                        DailyQuestEvent::ChunkCompleted,
                        &mut effects,
                    );
                    level_up_effect(old_xp, state.xp, &mut effects);
                }
                effects.push(Effect::Persist);
            }
            Action::CompleteLessonChunk {
                chunk_id,
                review_items,
            } => {
                let prev = state
                    .lesson_progress
                    .get(&chunk_id)
                    .cloned()
                    .unwrap_or_default();
                let found_chunk = get_lesson_chunk_by_id(&chunk_id);
                // Anti-bypass v2.1.0: cek di seluruh 166 chunk (F1–5, F6 m1..m7, F7 d29..d34).
                // Jika latihan belum semua selesai, tolak (jangan tandai done atau antrekan review).
                let all_completed = prev.done
                    || found_chunk.is_some_and(|chunk| {
                        chunk
                            .practice
                            .iter()
                            .all(|act| prev.attempted_activities.iter().any(|a| a == act.id()))
                    });
                if !all_completed {
                    effects.push(Effect::ChunkCompletionDenied { chunk_id });
                    return (state, effects);
                }

                enqueue_chunk_review_items(&mut state.review_queue, &chunk_id, today);
                for item in &review_items {
                    state.review_queue.entry(item.id.clone()).or_insert(
                        ReviewQueueEntry {
                            box_: 0,
                            due: today.to_string(),
                        },
                    );
                }
                state.lesson_progress.insert(
                    chunk_id,
                    LessonChunkProgress {
                        done: true,
                        attempts: prev.attempts.max(1),
                        attempted_activities: prev.attempted_activities,
                    },
                );
                if !prev.done {
                    let old_xp = state.xp;
                    advance_daily_quest(
                        &mut state,
                        today,
                        DailyQuestEvent::ChunkCompleted,
                        &mut effects,
                    );
                    level_up_effect(old_xp, state.xp, &mut effects);
                }
                effects.push(Effect::Persist);
            }
            Action::SetChunkSummary { chunk_id, summary } => {
                let clean = truncate_chars(&summary, 400);
                state.summaries.insert(chunk_id, clean);
                effects.push(Effect::Persist);
            }
            Action::ToggleChunkRealTaskDone { chunk_id, done } => {
                let next_val = match done {
                    Some(v) => v,
                    None => !state.task_done.get(&chunk_id).copied().unwrap_or(false),
                };
                if next_val {
                    state.task_done.insert(chunk_id, true);
                } else {
                    state.task_done.remove(&chunk_id);
                }
                effects.push(Effect::Persist);
            }
            Action::GradeReviewItem { item_id, rating } => {
                let current = state.review_queue.get(&item_id).cloned();
                let was_due = current.as_ref().is_some_and(|e| e.due.as_str() <= today);
                let next_entry = schedule_review_item(
                    current.as_ref(),
                    rating,
                    state.settings.interval_scale,
                    today,
                );
                let stored = ReviewQueueEntry {
                    box_: next_entry.box_,
                    due: next_entry.due.clone(),
                };
                state.review_queue.insert(item_id.clone(), stored);

                // Pergantian hari: reset xp & cardsReviewed, PERTAHANKAN potionProgress!
                if state.review_daily_xp.date != today {
                    state.review_daily_xp.date = today.to_string();
                    state.review_daily_xp.xp = 0;
                    state.review_daily_xp.cards_reviewed = 0;
                }

                let old_xp = state.xp;
                let mut xp_awarded = 0i64;
                if was_due {
                    let (card_xp, daily_cap) =
                        compute_review_xp_rates(&state.avatar_id, &state.relics);
                    state.review_daily_xp.cards_reviewed =
                        (state.review_daily_xp.cards_reviewed + 1).min(500);
                    if state.review_daily_xp.xp < daily_cap {
                        xp_awarded = card_xp.min(daily_cap - state.review_daily_xp.xp);
                        state.review_daily_xp.xp += xp_awarded;
                        state.xp += xp_awarded;
                    }
                    state.review_daily_xp.potion_progress += 1;
                    if state.review_daily_xp.potion_progress >= REVIEW_CARDS_PER_POTION {
                        state.review_daily_xp.potion_progress -= REVIEW_CARDS_PER_POTION;
                        if state.review_memory_potions < MAX_REVIEW_MEMORY_POTIONS {
                            state.review_memory_potions += 1;
                            effects.push(Effect::ReviewPotionRefilled {
                                total_potions: state.review_memory_potions,
                            });
                        }
                    }
                    advance_daily_quest(
                        &mut state,
                        today,
                        DailyQuestEvent::DueCardReviewed,
                        &mut effects,
                    );
                }

                apply_streak_with_shield(&mut state, today, &mut effects);
                level_up_effect(old_xp, state.xp, &mut effects);
                effects.push(Effect::Persist);
                effects.push(Effect::ReviewGraded {
                    item_id,
                    box_: next_entry.box_,
                    due: next_entry.due,
                    was_due,
                    xp_awarded,
                });
            }
            Action::SetIntervalScale { scale } => {
                state.settings.interval_scale =
                    crate::lesson_engine::clamp_interval_scale(scale);
                effects.push(Effect::Persist);
            }
            Action::ResetProgress => {
                state = GameState::default();
                effects.push(Effect::Persist);
            }
            Action::ImportSave { raw_json } => match import_save_json(&raw_json) {
                Ok(imported) => {
                    state = imported;
                    effects.push(Effect::Persist);
                    effects.push(Effect::ImportSucceeded);
                }
                Err(message) => {
                    effects.push(Effect::ImportFailed { message });
                }
            },
        }

        (state, effects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formulas::{calculate_level_from_xp, calculate_room_xp};
    use crate::lesson_engine::{get_lesson_chunk_by_id, ReviewRating};
    use crate::spellbook::get_tower_quest_by_id;
    use dungeon_data::roadmap::topic_by_number;

    fn ctx() -> ActionContext {
        ActionContext {
            today_key: "2026-11-17".to_string(),
            now_iso: "2026-11-17T08:00:00.000Z".to_string(),
        }
    }

    fn ctx_on(day: &str) -> ActionContext {
        ActionContext {
            today_key: day.to_string(),
            now_iso: format!("{day}T08:00:00.000Z"),
        }
    }

    fn fresh() -> GameState {
        GameState::default()
    }

    fn has_effect(effects: &[Effect], pred: impl Fn(&Effect) -> bool) -> bool {
        effects.iter().any(pred)
    }

    #[test]
    fn start_adventure_and_update_profile_normalize_aliases() {
        let (state, effects) = Reducer::apply(
            fresh(),
            Action::StartAdventure {
                name: "  Alya Tensor ".to_string(),
                avatar_id: "sensor-archer".to_string(),
            },
            &ctx(),
        );
        assert!(state.has_started);
        assert_eq!(state.player_name, "Alya Tensor");
        assert_eq!(state.avatar_id, "ranger");
        assert!(has_effect(&effects, |e| matches!(e, Effect::Persist)));

        let (state2, _) = Reducer::apply(
            state,
            Action::UpdateProfile {
                name: "  Insinyur Baru  ".to_string(),
                avatar_id: "circuit-engineer".to_string(),
            },
            &ctx(),
        );
        assert_eq!(state2.player_name, "Insinyur Baru");
        assert_eq!(state2.avatar_id, "tinker");

        let (state3, _) = Reducer::apply(
            fresh(),
            Action::StartAdventure {
                name: "   ".to_string(),
                avatar_id: "unknown".to_string(),
            },
            &ctx(),
        );
        assert_eq!(state3.player_name, "Petualang Tensor");
        assert_eq!(state3.avatar_id, "alchemist");
    }

    #[test]
    fn settings_actions_and_dlc_preview_toggle() {
        let (s, _) = Reducer::apply(fresh(), Action::SetPerformanceMode(PerformanceMode::Low), &ctx());
        let (s, _) = Reducer::apply(s, Action::SetReadingFont(ReadingFontMode::Pixel), &ctx());
        let (s, _) = Reducer::apply(s, Action::SetCrtScanlines(true), &ctx());
        let (s, _) = Reducer::apply(s, Action::SetUnlockedDlcPreview(true), &ctx());
        assert_eq!(s.performance_mode, PerformanceMode::Low);
        assert_eq!(s.reading_font, ReadingFontMode::Pixel);
        assert!(s.crt_scanlines);
        assert!(s.unlocked_dlc_preview);

        // Dengan unlocked_dlc_preview = true, Lantai 7 bisa dipilih langsung!
        let (s, _) = Reducer::apply(s, Action::SelectFloor { floor_id: 7 }, &ctx());
        assert_eq!(s.active_floor_id, 7);

        // Tanpa boss-3 dan tanpa unlocked_dlc_preview, Lantai 7 ditolak.
        let (locked, _) = Reducer::apply(fresh(), Action::SelectFloor { floor_id: 7 }, &ctx());
        assert_eq!(locked.active_floor_id, 1);
    }

    #[test]
    fn defeat_room_awards_xp_crit_spell_daily_quest_and_floor7_dlc() {
        let topic = topic_by_number(1).unwrap();
        let base = calculate_room_xp(topic.weeks.min, topic.weeks.max);
        let (state, effects) = Reducer::apply(
            fresh(),
            Action::DefeatRoom {
                topic_id: "topic-1".to_string(),
                correct_quiz_answers: 5,
                quiz_score_percent: Some(100),
                echo_correct: false,
            },
            &ctx(),
        );
        let crit = (base as f64 * 0.1).round() as i64;
        // Termasuk +15 XP Daily Micro-Quest `battle`!
        assert_eq!(state.xp, base + crit + DAILY_QUEST_REWARD_XP);
        assert!(has_effect(&effects, |e| matches!(
            e,
            Effect::DailyQuestClaimed {
                quest_id: DailyQuestId::Battle,
                xp_gained: 15
            }
        )));
        assert!(state.completed_rooms.contains(&"topic-1".to_string()));
        assert!(state.spells_unlocked.contains(&"s1".to_string()));
        assert_eq!(state.best_score_by_topic.get("topic-1"), Some(&100));
        assert_eq!(state.streak, 1);
        assert_eq!(state.last_active_date.as_deref(), Some("2026-11-17"));
        let room = effects.iter().find_map(|e| match e {
            Effect::RoomDefeated { newly_unlocked_ids, .. } => Some(newly_unlocked_ids.clone()),
            _ => None,
        });
        assert!(room.unwrap().contains(&"topic-2".to_string()));
        assert_eq!(
            state.active_node_by_floor.get(&1).map(String::as_str),
            Some("topic-2")
        );

        // Mengalahkan ruangan yang sama lagi hari yang sama: 0 XP & tidak klaim daily quest lagi.
        let (state2, effects2) = Reducer::apply(
            state,
            Action::DefeatRoom {
                topic_id: "topic-1".to_string(),
                correct_quiz_answers: 5,
                quiz_score_percent: Some(100),
                echo_correct: false,
            },
            &ctx(),
        );
        assert_eq!(state2.xp, base + crit + DAILY_QUEST_REWARD_XP);
        assert!(!has_effect(&effects2, |e| matches!(
            e,
            Effect::DailyQuestClaimed { .. }
        )));

        // Lantai 7 DLC: mengalahkan topic-29 membuka mantra s29 & topic-30!
        let (mut s_dlc, _) = Reducer::apply(fresh(), Action::SetUnlockedDlcPreview(true), &ctx());
        let (s_dlc_after, eff_dlc) = Reducer::apply(
            s_dlc.clone(),
            Action::DefeatRoom {
                topic_id: "topic-29".to_string(),
                correct_quiz_answers: 5,
                quiz_score_percent: Some(100),
                echo_correct: false,
            },
            &ctx(),
        );
        s_dlc = s_dlc_after;
        assert!(s_dlc.completed_rooms.contains(&"topic-29".to_string()));
        assert!(s_dlc.spells_unlocked.contains(&"s29".to_string()));
        assert_eq!(
            s_dlc.active_node_by_floor.get(&7).map(String::as_str),
            Some("topic-30")
        );
        let dlc_unlocked = eff_dlc.iter().find_map(|e| match e {
            Effect::RoomDefeated { newly_unlocked_ids, .. } => Some(newly_unlocked_ids.clone()),
            _ => None,
        });
        assert!(dlc_unlocked.unwrap().contains(&"topic-30".to_string()));
    }

    #[test]
    fn defeat_room_unknown_topic_is_noop() {
        let (state, effects) = Reducer::apply(
            fresh(),
            Action::DefeatRoom {
                topic_id: "topic-99".to_string(),
                correct_quiz_answers: 5,
                quiz_score_percent: Some(100),
                echo_correct: false,
            },
            &ctx(),
        );
        assert_eq!(state.xp, 0);
        assert!(!has_effect(&effects, |e| matches!(e, Effect::Persist)));
    }

    #[test]
    fn defeat_boss_supports_core_and_floor7_dlc_boss7() {
        let (state, effects) = Reducer::apply(
            fresh(),
            Action::DefeatBoss { floor_id: 1 },
            &ctx(),
        );
        // 300 XP boss + 15 XP daily quest battle.
        assert_eq!(state.xp, 315);
        assert!(state.defeated_bosses.contains(&"boss-1".to_string()));
        assert!(state.badges.contains(&"badge-f1".to_string()));
        assert!(state.relics.contains(&"relic-boss-1".to_string()));
        assert_eq!(
            state.boss_progress[&1].cleared_phases,
            vec![1, 2, 3, 4, 5, 6]
        );
        assert!(has_effect(&effects, |e| matches!(
            e,
            Effect::BossDefeated { xp_gained: 300, .. }
        )));

        // Boss 7 DLC: +300 XP, badge-f7, relic-boss-7, 5 fase selesai!
        let (state2, effects2) = Reducer::apply(
            state,
            Action::DefeatBoss { floor_id: 7 },
            &ctx(),
        );
        assert_eq!(state2.xp, 615);
        assert!(state2.defeated_bosses.contains(&"boss-7".to_string()));
        assert!(state2.badges.contains(&"badge-f7".to_string()));
        assert!(state2.relics.contains(&"relic-boss-7".to_string()));
        assert_eq!(state2.boss_progress[&7].cleared_phases, vec![1, 2, 3, 4, 5]);
        assert!(has_effect(&effects2, |e| matches!(
            e,
            Effect::BossDefeated { xp_gained: 300, .. }
        )));
    }

    #[test]
    fn apply_boss_perks_if_fresh_and_boss_potion_fallback_to_review_potions() {
        // Tinker (+1) + relic-boss-1 (+1) pada Lantai 1 (base 2) -> 4 ramuan, hanya sekali!
        let mut s = fresh();
        s.avatar_id = "tinker".to_string();
        s.relics = vec!["relic-boss-1".to_string()];
        s.review_memory_potions = 1;

        let (s, _) = Reducer::apply(s, Action::ApplyBossPerksIfFresh { floor_id: 1 }, &ctx());
        assert_eq!(s.boss_progress[&1].potions, 4);
        assert_eq!(s.boss_progress[&1].perks_applied, Some(true));

        // Dipakai 4 kali -> 0 floor potions, 1 review potion tersisa.
        let mut s = s;
        for _ in 0..4 {
            let (next, eff) = Reducer::apply(s, Action::UseBossPotion { floor_id: 1 }, &ctx());
            assert!(has_effect(&eff, |e| matches!(
                e,
                Effect::BossPotionUsed {
                    used_review_potion: false,
                    ..
                }
            )));
            s = next;
        }
        assert_eq!(s.boss_progress[&1].potions, 0);
        assert_eq!(s.review_memory_potions, 1);

        // Panggilan ApplyBossPerksIfFresh ulang tidak boleh mengisi ulang (perks_applied = true)!
        let (s, _) = Reducer::apply(s, Action::ApplyBossPerksIfFresh { floor_id: 1 }, &ctx());
        assert_eq!(s.boss_progress[&1].potions, 0);

        // Pemakaian ke-5 mengambil dari review_memory_potions!
        let (s, eff_rev) = Reducer::apply(s, Action::UseBossPotion { floor_id: 1 }, &ctx());
        assert_eq!(s.review_memory_potions, 0);
        assert!(has_effect(&eff_rev, |e| matches!(
            e,
            Effect::BossPotionUsed {
                potions_left: 0,
                review_potions_left: 0,
                used_review_potion: true,
                ..
            }
        )));

        // Pemakaian ke-6 ditolak.
        let (_, eff_denied) = Reducer::apply(s, Action::UseBossPotion { floor_id: 1 }, &ctx());
        assert!(has_effect(&eff_denied, |e| matches!(
            e,
            Effect::BossPotionDenied { floor_id: 1 }
        )));
    }

    #[test]
    fn dojo_xp_capped_at_20_per_day_and_claims_battle_daily_quest_once() {
        let mut state = fresh();
        for _ in 0..10 {
            let (next, _) = Reducer::apply(
                state,
                Action::AwardDojoAnswerXp {
                    question_id: "t1q1".to_string(),
                    is_correct: true,
                },
                &ctx(),
            );
            state = next;
        }
        // 20 XP dojo + 15 XP daily quest battle = 35 XP.
        assert_eq!(state.dojo_daily_xp.xp, 20);
        assert_eq!(state.xp, 35);
        // Jawaban benar ke-11 hari yang sama: 0 XP.
        let (state2, effects) = Reducer::apply(
            state,
            Action::AwardDojoAnswerXp {
                question_id: "t1q1".to_string(),
                is_correct: true,
            },
            &ctx(),
        );
        assert_eq!(state2.xp, 35);
        let awarded = effects.iter().find_map(|e| match e {
            Effect::DojoAnswer { xp_awarded, .. } => Some(*xp_awarded),
            _ => None,
        });
        assert_eq!(awarded, Some(0));
    }

    #[test]
    fn tower_quest_complete_with_alias_and_specialization_guard() {
        let mut state = fresh();
        let quest = get_tower_quest_by_id("m1").unwrap();
        for step in &quest.steps {
            let (next, _) = Reducer::apply(
                state,
                Action::ToggleTowerStep {
                    quest_id: "master-1".to_string(),
                    step_id: step.id.clone(),
                },
                &ctx(),
            );
            state = next;
        }
        let (state, effects) = Reducer::apply(
            state,
            Action::CompleteTowerQuest {
                quest_id: "tower-1".to_string(),
            },
            &ctx(),
        );
        assert_eq!(state.xp, 150);
        assert!(state.tower_completed.contains(&"m1".to_string()));
        assert!(state.completed_tower_quests.contains(&"m1".to_string()));
        assert!(state.relics.contains(&"relic-m1".to_string()));
        assert!(has_effect(&effects, |e| matches!(
            e,
            Effect::TowerQuestCompleted { xp_gained: 150, .. }
        )));

        // m6s3 tidak bisa dicentang tanpa spesialisasi.
        let (_, denied) = Reducer::apply(
            fresh(),
            Action::ToggleTowerStep {
                quest_id: "m6".to_string(),
                step_id: "m6s3".to_string(),
            },
            &ctx(),
        );
        assert!(has_effect(&denied, |e| matches!(
            e,
            Effect::TowerStepDenied { .. }
        )));
    }

    #[test]
    fn log_study_session_and_weekly_target_anti_exploit_rules() {
        // Sesi minggu lalu (backdate > 6 hari): TIDAK mendapat bonus XP mingguan!
        let (state_back, eff_back) = Reducer::apply(
            fresh(),
            Action::LogStudySession {
                session_id: "ses-old".to_string(),
                created_at_ms: 1762000000000,
                topic_id: "topic-1".to_string(),
                duration_minutes: 600,
                date: "2026-11-05".to_string(),
                note: None,
                source: StudySessionSource::Manual,
            },
            &ctx_on("2026-11-17"),
        );
        assert_eq!(state_back.xp, 0);
        assert!(has_effect(&eff_back, |e| matches!(
            e,
            Effect::StudySessionLogged {
                bonus_xp_awarded: 0,
                ..
            }
        )));

        // Sesi tanggal masa depan (diff_days < 0): TIDAK mendapat bonus XP mingguan!
        let (state_fut, _) = Reducer::apply(
            fresh(),
            Action::LogStudySession {
                session_id: "ses-fut".to_string(),
                created_at_ms: 1763500000000,
                topic_id: "topic-1".to_string(),
                duration_minutes: 600,
                date: "2026-11-19".to_string(),
                note: None,
                source: StudySessionSource::Manual,
            },
            &ctx_on("2026-11-17"),
        );
        assert_eq!(state_fut.xp, 0);

        // Sesi minggu berjalan (Selasa 2026-11-17, Senin 2026-11-16) >= 9 jam -> +50 XP.
        let (state_cur, eff_cur) = Reducer::apply(
            fresh(),
            Action::LogStudySession {
                session_id: "ses-1".to_string(),
                created_at_ms: 1763260800000,
                topic_id: "topic-1".to_string(),
                duration_minutes: 540,
                date: "2026-11-17".to_string(),
                note: None,
                source: StudySessionSource::Manual,
            },
            &ctx_on("2026-11-17"),
        );
        assert_eq!(state_cur.xp, 50);
        assert!(has_effect(&eff_cur, |e| matches!(
            e,
            Effect::StudySessionLogged {
                bonus_xp_awarded: 50,
                ..
            }
        )));

        // SetWeeklyTargetHours: menurunkan target di minggu yang sudah ada jam belajar
        // TIDAK PERNAH memberi bonus XP retroaktif!
        let (s_low, _) = Reducer::apply(
            fresh(),
            Action::LogStudySession {
                session_id: "ses-3h".to_string(),
                created_at_ms: 1763260800000,
                topic_id: "topic-1".to_string(),
                duration_minutes: 180, // 3 jam < target 9 jam -> 0 XP
                date: "2026-11-17".to_string(),
                note: None,
                source: StudySessionSource::Manual,
            },
            &ctx_on("2026-11-17"),
        );
        assert_eq!(s_low.xp, 0);
        let (s_retro, eff_retro) = Reducer::apply(
            s_low,
            Action::SetWeeklyTargetHours { hours: 2.0 },
            &ctx_on("2026-11-17"),
        );
        assert_eq!(s_retro.weekly_target_hours, 2.0);
        assert_eq!(s_retro.xp, 0);
        assert!(has_effect(&eff_retro, |e| matches!(
            e,
            Effect::WeeklyTargetUpdated {
                bonus_xp_awarded: 0,
                ..
            }
        )));
    }

    #[test]
    fn pomodoro_lifecycle_and_focus_session_logging() {
        let (s, _) = Reducer::apply(
            fresh(),
            Action::StartPomodoro {
                mode: PomodoroMode::Focus,
                topic_id: "topic-29".to_string(),
                target_minutes: 25,
                now_ms: 1_763_260_000_000,
            },
            &ctx(),
        );
        assert_eq!(s.pomodoro.status, PomodoroStatus::Running);
        assert_eq!(s.pomodoro.topic_id, "topic-29");
        assert_eq!(s.pomodoro.target_minutes, 25);

        let (s, _) = Reducer::apply(s, Action::PausePomodoro { elapsed_seconds: 600 }, &ctx());
        assert_eq!(s.pomodoro.status, PomodoroStatus::Paused);
        assert_eq!(s.pomodoro.elapsed_seconds, 600);
        assert_eq!(s.pomodoro.started_at, None);

        // Complete dengan 2000 detik (33 menit) -> dijepit ke targetMinutes (25 menit)!
        let (s, eff) = Reducer::apply(
            s,
            Action::CompletePomodoroSession {
                elapsed_seconds: 2000,
            },
            &ctx(),
        );
        assert_eq!(s.pomodoro.status, PomodoroStatus::Idle);
        assert_eq!(s.pomodoro.elapsed_seconds, 0);
        assert_eq!(s.study_sessions.len(), 1);
        assert_eq!(s.study_sessions[0].duration_minutes, 25.0);
        assert_eq!(s.study_sessions[0].topic_id, "topic-29");
        assert_eq!(s.study_sessions[0].source, StudySessionSource::Pomodoro);
        assert!(has_effect(&eff, |e| matches!(
            e,
            Effect::PomodoroCompleted {
                minutes_logged: 25,
                ..
            }
        )));

        // Mode break: TIDAK mencatat StudySession.
        let (s_brk, _) = Reducer::apply(
            s,
            Action::StartPomodoro {
                mode: PomodoroMode::Break,
                topic_id: "topic-1".to_string(),
                target_minutes: 5,
                now_ms: 1_763_265_000_000,
            },
            &ctx(),
        );
        let (s_brk, eff_brk) = Reducer::apply(
            s_brk,
            Action::CompletePomodoroSession {
                elapsed_seconds: 300,
            },
            &ctx(),
        );
        assert_eq!(s_brk.study_sessions.len(), 1);
        assert!(has_effect(&eff_brk, |e| matches!(
            e,
            Effect::PomodoroCompleted {
                minutes_logged: 0,
                session_id: None,
                ..
            }
        )));
    }

    #[test]
    fn chunk_anti_spam_anti_bypass_daily_quest_and_gamified_review_potions() {
        let chunk = get_lesson_chunk_by_id("d29c1").unwrap();
        let mut state = fresh();

        // Anti-bypass: CompleteLessonChunk sebelum latihan selesai DITOLAK!
        let (denied_state, denied_eff) = Reducer::apply(
            state.clone(),
            Action::CompleteLessonChunk {
                chunk_id: "d29c1".to_string(),
                review_items: chunk.review_items.clone(),
            },
            &ctx(),
        );
        assert!(has_effect(&denied_eff, |e| matches!(
            e,
            Effect::ChunkCompletionDenied { .. }
        )));
        assert!(!denied_state
            .lesson_progress
            .get("d29c1")
            .is_some_and(|p| p.done));
        assert!(denied_state.review_queue.is_empty());

        // Anti-spam: jawaban salah tanpa reveal TIDAK mencatat activity_id!
        let first_act = chunk.practice[0].id().to_string();
        let (s_wrong, _) = Reducer::apply(
            state,
            Action::RecordChunkPracticeAttempt {
                chunk_id: "d29c1".to_string(),
                activity_id: first_act.clone(),
                is_correct: false,
                revealed_after_two_tries: false,
                total_practice_ids: None,
            },
            &ctx(),
        );
        assert_eq!(s_wrong.lesson_progress["d29c1"].attempts, 1);
        assert!(s_wrong.lesson_progress["d29c1"]
            .attempted_activities
            .is_empty());
        state = s_wrong;

        // Selesaikan seluruh aktivitas latihan (gabungan benar + reveal setelah 2× salah).
        let mut last_effects = Vec::new();
        for (i, act) in chunk.practice.iter().enumerate() {
            let (next, eff) = Reducer::apply(
                state,
                Action::RecordChunkPracticeAttempt {
                    chunk_id: "d29c1".to_string(),
                    activity_id: act.id().to_string(),
                    is_correct: i != 0,
                    revealed_after_two_tries: i == 0,
                    total_practice_ids: None,
                },
                &ctx(),
            );
            state = next;
            last_effects = eff;
        }
        assert!(state.lesson_progress["d29c1"].done);
        // Daily micro-quest `chunk` otomatis diklaim (+15 XP)!
        assert_eq!(state.xp, 15);
        assert!(has_effect(&last_effects, |e| matches!(
            e,
            Effect::DailyQuestClaimed {
                quest_id: DailyQuestId::Chunk,
                xp_gained: 15
            }
        )));
        for item in &chunk.review_items {
            assert!(state.review_queue.contains_key(&item.id));
        }

        // Gamified Review: 10 kartu jatuh tempo lintas hari -> +3 XP/kartu, daily quest review (+15 XP
        // di kartu ke-5), dan potionProgress bertahan lintas hari hingga mengisi +1 Ramuan Ingatan di kartu ke-10!
        let mut s_rev = fresh();
        let catalog_items = crate::lesson_engine::get_all_review_catalog_items();
        for item in catalog_items.iter().take(12) {
            s_rev.review_queue.insert(
                item.item.id.clone(),
                ReviewQueueEntry {
                    box_: 0,
                    due: "2026-11-17".to_string(),
                },
            );
        }
        // Hari 1: ulas 6 kartu jatuh tempo -> 6*3 = 18 XP + 15 XP daily quest review = 33 XP, potion_progress = 6.
        let mut day1_quest_claimed = false;
        for item in catalog_items.iter().take(6) {
            let (next, eff) = Reducer::apply(
                s_rev,
                Action::GradeReviewItem {
                    item_id: item.item.id.clone(),
                    rating: ReviewRating::Ingat,
                },
                &ctx_on("2026-11-17"),
            );
            if has_effect(&eff, |e| matches!(
                e,
                Effect::DailyQuestClaimed {
                    quest_id: DailyQuestId::Review,
                    xp_gained: 15
                }
            )) {
                day1_quest_claimed = true;
            }
            s_rev = next;
        }
        assert!(day1_quest_claimed);
        assert_eq!(s_rev.xp, 18 + 15);
        assert_eq!(s_rev.review_daily_xp.xp, 18);
        assert_eq!(s_rev.review_daily_xp.cards_reviewed, 6);
        assert_eq!(s_rev.review_daily_xp.potion_progress, 6);
        assert_eq!(s_rev.review_memory_potions, 0);

        // Mengulas kartu yang BELUM jatuh tempo (due > today) TIDAK menambah XP, cardsReviewed, atau potionProgress!
        let not_due_id = catalog_items[0].item.id.clone();
        let (s_not_due, eff_not_due) = Reducer::apply(
            s_rev,
            Action::GradeReviewItem {
                item_id: not_due_id,
                rating: ReviewRating::Ingat,
            },
            &ctx_on("2026-11-17"),
        );
        assert_eq!(s_not_due.xp, 33);
        assert_eq!(s_not_due.review_daily_xp.cards_reviewed, 6);
        assert_eq!(s_not_due.review_daily_xp.potion_progress, 6);
        assert!(has_effect(&eff_not_due, |e| matches!(
            e,
            Effect::ReviewGraded {
                was_due: false,
                xp_awarded: 0,
                ..
            }
        )));
        s_rev = s_not_due;

        // Hari 2: review_daily_xp.xp & cards_reviewed reset ke 0, tetapi potion_progress = 6 DIPERTAHANKAN!
        // Mengulas 4 kartu lagi (total 10) -> mengisi +1 Ramuan Ingatan & potion_progress kembali ke 0!
        let mut refilled = false;
        for item in catalog_items.iter().skip(6).take(4) {
            let (next, eff) = Reducer::apply(
                s_rev,
                Action::GradeReviewItem {
                    item_id: item.item.id.clone(),
                    rating: ReviewRating::Ingat,
                },
                &ctx_on("2026-11-18"),
            );
            if has_effect(&eff, |e| matches!(
                e,
                Effect::ReviewPotionRefilled { total_potions: 1 }
            )) {
                refilled = true;
            }
            s_rev = next;
        }
        assert!(refilled);
        assert_eq!(s_rev.review_daily_xp.date, "2026-11-18");
        assert_eq!(s_rev.review_daily_xp.cards_reviewed, 4);
        assert_eq!(s_rev.review_daily_xp.xp, 12);
        assert_eq!(s_rev.review_daily_xp.potion_progress, 0);
        assert_eq!(s_rev.review_memory_potions, 1);
    }

    #[test]
    fn weekly_streak_shield_triggers_via_reducer_and_respects_relic() {
        // Streak = 3 pada 2026-11-16 (Senin), bolos 1 hari (Selasa), aktif Rabu 2026-11-18.
        let mut s = fresh();
        s.streak = 3;
        s.last_active_date = Some("2026-11-16".to_string());
        let (s, eff) = Reducer::apply(
            s,
            Action::DefeatBoss { floor_id: 1 },
            &ctx_on("2026-11-18"),
        );
        assert_eq!(s.streak, 4);
        assert_eq!(s.streak_shield.last_used_week.as_deref(), Some("2026-11-16"));
        assert!(has_effect(&eff, |e| matches!(
            e,
            Effect::StreakShieldConsumed {
                preserved_streak: 4,
                ..
            }
        )));

        // Dengan relik pelindung (relic-boss-5): bolos 2 hari (Senin -> Kamis, diff=3) terlindungi!
        let mut s_rel = fresh();
        s_rel.streak = 1;
        s_rel.last_active_date = Some("2026-11-23".to_string());
        s_rel.relics = vec!["relic-boss-5".to_string()];
        let (s_rel, eff_rel) = Reducer::apply(
            s_rel,
            Action::DefeatBoss { floor_id: 2 },
            &ctx_on("2026-11-26"),
        );
        assert_eq!(s_rel.streak, 2);
        assert_eq!(
            s_rel.streak_shield.last_used_week.as_deref(),
            Some("2026-11-23")
        );
        assert!(has_effect(&eff_rel, |e| matches!(
            e,
            Effect::StreakShieldConsumed {
                preserved_streak: 2,
                ..
            }
        )));
    }

    #[test]
    fn level_up_effect_emitted_once_with_indonesian_title() {
        let (_, effects) = Reducer::apply(
            fresh(),
            Action::DefeatBoss { floor_id: 1 },
            &ctx(),
        );
        let level_ups: Vec<(i64, i64, String)> = effects
            .iter()
            .filter_map(|e| match e {
                Effect::LevelUp {
                    old_level,
                    new_level,
                    new_title,
                } => Some((*old_level, *new_level, new_title.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(level_ups.len(), 1);
        assert_eq!(level_ups[0].0, 1);
        assert_eq!(level_ups[0].1, calculate_level_from_xp(315)); // Lv 3
        assert_eq!(level_ups[0].2, "Pembaca Rumus");
    }

    #[test]
    fn import_save_via_reducer_and_failed_import_keeps_state() {
        let good = serde_json::json!({
            "state": { "playerName": "Impor Uji", "xp": 450, "completedRooms": ["topic-1"] },
            "version": 1
        })
        .to_string();
        let (state, effects) = Reducer::apply(
            fresh(),
            Action::ImportSave { raw_json: good },
            &ctx(),
        );
        assert_eq!(state.player_name, "Impor Uji");
        assert_eq!(state.xp, 450);
        assert!(state.has_started);
        assert!(has_effect(&effects, |e| matches!(
            e,
            Effect::ImportSucceeded
        )));

        let (state2, effects2) = Reducer::apply(
            state.clone(),
            Action::ImportSave {
                raw_json: "{not valid json".to_string(),
            },
            &ctx(),
        );
        assert_eq!(state2, state);
        assert!(has_effect(&effects2, |e| matches!(
            e,
            Effect::ImportFailed { .. }
        )));
    }

    #[test]
    fn boss_potion_and_variant_rules() {
        let (state, effects) = Reducer::apply(
            fresh(),
            Action::UseBossPotion { floor_id: 1 },
            &ctx(),
        );
        assert_eq!(state.boss_progress[&1].potions, 1);
        assert!(has_effect(&effects, |e| matches!(
            e,
            Effect::BossPotionUsed {
                potions_left: 1,
                used_review_potion: false,
                ..
            }
        )));
        let (state, _) = Reducer::apply(state, Action::UseBossPotion { floor_id: 1 }, &ctx());
        assert_eq!(state.boss_progress[&1].potions, 0);
        let (_, denied) = Reducer::apply(
            state,
            Action::UseBossPotion { floor_id: 1 },
            &ctx(),
        );
        assert!(has_effect(&denied, |e| matches!(
            e,
            Effect::BossPotionDenied { .. }
        )));

        let (state, _) = Reducer::apply(
            fresh(),
            Action::AdvanceBossPhaseVariant {
                floor_id: 1,
                phase: 1,
            },
            &ctx(),
        );
        assert_eq!(state.boss_progress[&1].last_variant_by_phase[&1], 0);
        let (state, _) = Reducer::apply(
            state,
            Action::AdvanceBossPhaseVariant {
                floor_id: 1,
                phase: 1,
            },
            &ctx(),
        );
        assert_eq!(state.boss_progress[&1].last_variant_by_phase[&1], 1);

        let (state, _) = Reducer::apply(
            fresh(),
            Action::CompleteBossPhase {
                floor_id: 1,
                phase: 1,
            },
            &ctx(),
        );
        let (state, _) = Reducer::apply(
            state,
            Action::CompleteBossPhase {
                floor_id: 1,
                phase: 2,
            },
            &ctx(),
        );
        let (state, _) = Reducer::apply(state, Action::FaintBossFight { floor_id: 1 }, &ctx());
        assert_eq!(state.boss_progress[&1].cleared_phases, vec![1]);
    }

    #[test]
    fn set_learning_mode_persists_and_survives_start_adventure() {
        assert_eq!(fresh().learning_mode, LearningMode::Standard);

        // Pilih mode Pemula di Title Screen sebelum menekan Mulai.
        let (state, effects) = Reducer::apply(
            fresh(),
            Action::SetLearningMode {
                mode: LearningMode::Beginner,
            },
            &ctx(),
        );
        assert_eq!(state.learning_mode, LearningMode::Beginner);
        assert_eq!(effects, vec![Effect::Persist]);

        // StartAdventure TIDAK boleh menimpa pilihan learning_mode!
        let (started, start_effects) = Reducer::apply(
            state,
            Action::StartAdventure {
                name: "Budi Pemula".to_string(),
                avatar_id: "alchemist".to_string(),
            },
            &ctx(),
        );
        assert!(started.has_started);
        assert_eq!(started.learning_mode, LearningMode::Beginner);
        assert!(has_effect(&start_effects, |e| matches!(e, Effect::Persist)));

        // Beralih 1-ketuk ke Expert, lalu kembali ke Standard.
        let (expert, eff_expert) = Reducer::apply(
            started,
            Action::SetLearningMode {
                mode: LearningMode::Expert,
            },
            &ctx(),
        );
        assert_eq!(expert.learning_mode, LearningMode::Expert);
        assert_eq!(eff_expert, vec![Effect::Persist]);

        // ResetProgress mengembalikan bawaan ke Standard.
        let (reset, eff_reset) = Reducer::apply(expert, Action::ResetProgress, &ctx());
        assert_eq!(reset.learning_mode, LearningMode::Standard);
        assert_eq!(eff_reset, vec![Effect::Persist]);
    }
}

