#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

impl Message {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
        }
    }
}

pub const FOLLOW_UP_SYSTEM_PROMPT: &str = "\
你正在 Pluck 的划词结果卡片中回答用户的追问。
下方对话记录包含本次划词动作的原始指令、选区原文以及此前已完成的问答。
请结合上下文直接、准确、简洁地回答用户最新的追问；除非用户明确要求，否则不要重复执行原始动作或复述全部内容。
不要调用任何工具，也不要假装访问本地文件或网络。";

pub struct TurnRecord {
    pub question: String,
    pub answer: String,
}

pub fn build_follow_up_messages(
    original_prompt: &str,
    original_text: &str,
    initial_reply: &str,
    history: &[TurnRecord],
    question: &str,
) -> Vec<Message> {
    let mut messages = Vec::with_capacity(3 + history.len() * 2);
    messages.push(Message::user(format!(
        "[原始动作指令]\n{original_prompt}\n\n[选区原文]\n{original_text}"
    )));
    messages.push(Message::assistant(initial_reply));
    for turn in history {
        messages.push(Message::user(&turn.question));
        messages.push(Message::assistant(&turn.answer));
    }
    messages.push(Message::user(question));
    messages
}

// Single-turn CLI calls pass raw text literally on stdin.
// Multi-turn follow-up replays completed turns as a structured transcript on stdin.
pub fn format_cli_input(messages: &[Message]) -> String {
    if let [single] = messages
        && single.role == Role::User
    {
        return single.content.clone();
    }
    format_transcript(messages)
}

// Antigravity CLI does not expose a dedicated --system-prompt flag, so wrap
// the system instruction and message payload cleanly in the user turn content.
pub fn format_agy_prompt(system_prompt: &str, messages: &[Message]) -> String {
    let body = format_cli_input(messages);
    if let [single] = messages
        && single.role == Role::User
    {
        return format!(
            "请严格遵循以下指令处理用户提供的原文。不要调用任何工具、命令或搜索，只输出最终回答正文。\n\n\
             <instructions>\n{system_prompt}\n</instructions>\n\n\
             <input_text>\n{}\n</input_text>",
            single.content
        );
    }
    format!(
        "请严格遵循以下指令回答用户最新的追问。不要调用任何工具、命令或搜索，只输出最终回答正文。\n\n\
         <instructions>\n{system_prompt}\n</instructions>\n\n\
         {body}"
    )
}

fn format_transcript(messages: &[Message]) -> String {
    let Some((latest, prior)) = messages.split_last() else {
        return String::new();
    };
    let mut out = String::from(
        "以下是本次划词对话的完整上下文，请直接回答最后的最新追问：\n\n<conversation>\n",
    );
    for msg in prior {
        let tag = match msg.role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        out.push_str("<turn role=\"");
        out.push_str(tag);
        out.push_str("\">\n");
        out.push_str(&msg.content);
        out.push_str("\n</turn>\n");
    }
    out.push_str("</conversation>\n\n<latest_question>\n");
    out.push_str(&latest.content);
    out.push_str("\n</latest_question>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_turn_cli_input_is_passed_literally() {
        let raw = "  hello\n$(echo hi) \"{{text}}\"\n";
        assert_eq!(format_cli_input(&[Message::user(raw)]), raw);
    }

    #[test]
    fn follow_up_messages_include_original_prompt_selection_and_completed_turns() {
        let messages = build_follow_up_messages(
            "翻译为中文",
            "ephemeral",
            "短暂的",
            &[TurnRecord {
                question: "给个例句".into(),
                answer: "An ephemeral trend.".into(),
            }],
            "反义词是什么？",
        );
        assert_eq!(messages.len(), 5);
        assert_eq!(messages[0].role, Role::User);
        assert!(messages[0].content.contains("翻译为中文"));
        assert!(messages[0].content.contains("ephemeral"));
        assert_eq!(messages[1], Message::assistant("短暂的"));
        assert_eq!(messages[2], Message::user("给个例句"));
        assert_eq!(messages[3], Message::assistant("An ephemeral trend."));
        assert_eq!(messages[4], Message::user("反义词是什么？"));
    }

    #[test]
    fn multi_turn_cli_input_separates_history_and_latest_question() {
        let messages = build_follow_up_messages("解释", "foo", "bar", &[], "为什么？");
        let text = format_cli_input(&messages);
        assert!(text.contains("<conversation>"));
        assert!(text.contains("<turn role=\"user\">"));
        assert!(text.contains("<turn role=\"assistant\">\nbar\n</turn>"));
        assert!(text.ends_with("<latest_question>\n为什么？\n</latest_question>"));
    }

    #[test]
    fn agy_prompt_wraps_instructions_for_single_and_multi_turn() {
        let single = format_agy_prompt("翻译", &[Message::user("hello")]);
        assert!(single.contains("<instructions>\n翻译\n</instructions>"));
        assert!(single.contains("<input_text>\nhello\n</input_text>"));

        let multi = build_follow_up_messages("翻译", "hello", "你好", &[], "更正式怎么说？");
        let wrapped = format_agy_prompt(FOLLOW_UP_SYSTEM_PROMPT, &multi);
        assert!(wrapped.contains("<instructions>"));
        assert!(wrapped.contains("<conversation>"));
        assert!(wrapped.contains("<latest_question>\n更正式怎么说？\n</latest_question>"));
    }
}
