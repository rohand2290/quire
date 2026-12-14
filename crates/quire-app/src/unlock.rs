//! The password loop for a locked PDF, kept apart from the dialog so it is tested on any OS.

/// Ask for passwords until one unlocks the file (true) or the user gives up (false). `ask` is
/// told whether the last password was wrong; `attempt` tries one.
pub fn ask_until_unlocked<E>(
    mut ask: impl FnMut(bool) -> Option<String>,
    mut attempt: impl FnMut(&str) -> Result<bool, E>,
) -> Result<bool, E> {
    let mut wrong = false;
    while let Some(password) = ask(wrong) {
        if attempt(&password)? {
            return Ok(true);
        }
        wrong = true;
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run the loop with these answers to the prompt; "quire" is the right password. Returns
    /// the outcome and the `wrong` flag of every prompt.
    fn run(answers: &[&str]) -> (bool, Vec<bool>) {
        let mut answers = answers.iter();
        let mut prompts = Vec::new();
        let unlocked = ask_until_unlocked(
            |wrong| {
                prompts.push(wrong);
                answers.next().map(|a| a.to_string())
            },
            |p| Ok::<_, ()>(p == "quire"),
        );
        (unlocked.unwrap(), prompts)
    }

    #[test]
    fn the_right_password_unlocks() {
        let answers = ["quire"];

        let (unlocked, _) = run(&answers);

        assert!(unlocked);
    }

    #[test]
    fn a_wrong_password_asks_again_and_says_so() {
        let answers = ["nope", "quire"];

        let (_, prompts) = run(&answers);

        assert_eq!(prompts, [false, true]);
    }

    #[test]
    fn cancelling_leaves_the_file_locked() {
        let answers = [];

        let (unlocked, _) = run(&answers);

        assert!(!unlocked);
    }

    #[test]
    fn a_file_that_stops_opening_ends_the_loop_with_its_error() {
        let ask = |_| Some("quire".to_string());

        let outcome = ask_until_unlocked(ask, |_| Err("gone"));

        assert_eq!(outcome, Err("gone"));
    }
}
