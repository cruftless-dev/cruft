use super::Runtime;

#[derive(Default)]
pub(crate) struct RuntimeEvalParseFlags {
    script_mode: bool,
    script_global_env_alias: bool,
    force_strict: bool,
    var_deletable: bool,
    parse_goal: Option<bool>,
}

impl RuntimeEvalParseFlags {
    pub(crate) fn set_script_mode(&mut self, global_env_alias: bool) {
        self.script_mode = true;
        self.script_global_env_alias = global_env_alias;
    }

    pub(crate) fn clear_script_mode(&mut self) {
        self.script_mode = false;
        self.script_global_env_alias = false;
    }

    pub(crate) fn take_script_mode(&mut self) -> bool {
        std::mem::replace(&mut self.script_mode, false)
    }

    pub(crate) fn take_script_global_env_alias(&mut self) -> bool {
        std::mem::replace(&mut self.script_global_env_alias, false)
    }

    pub(crate) fn parse_goal(&self) -> Option<bool> {
        self.parse_goal
    }

    pub(crate) fn set_parse_goal(&mut self, goal: Option<bool>) {
        self.parse_goal = goal;
    }

    pub(crate) fn clear_parse_goal(&mut self) {
        self.parse_goal = None;
    }

    pub(crate) fn replace_parse_goal(&mut self, goal: Option<bool>) -> Option<bool> {
        std::mem::replace(&mut self.parse_goal, goal)
    }

    pub(crate) fn set_force_strict(&mut self, force_strict: bool) {
        self.force_strict = force_strict;
    }

    pub(crate) fn take_force_strict(&mut self) -> bool {
        std::mem::replace(&mut self.force_strict, false)
    }

    pub(crate) fn replace_force_strict(&mut self, force_strict: bool) -> bool {
        std::mem::replace(&mut self.force_strict, force_strict)
    }

    pub(crate) fn set_var_deletable(&mut self, var_deletable: bool) {
        self.var_deletable = var_deletable;
    }

    pub(crate) fn take_var_deletable(&mut self) -> bool {
        std::mem::replace(&mut self.var_deletable, false)
    }

    pub(crate) fn replace_var_deletable(&mut self, var_deletable: bool) -> bool {
        std::mem::replace(&mut self.var_deletable, var_deletable)
    }
}

impl Runtime {
    pub fn set_pending_parse_goal(&mut self, goal: Option<bool>) {
        self.eval_parse_flags.set_parse_goal(goal);
    }

    pub fn pending_parse_goal(&self) -> Option<bool> {
        self.eval_parse_flags.parse_goal()
    }

    pub fn replace_pending_parse_goal(&mut self, goal: Option<bool>) -> Option<bool> {
        self.eval_parse_flags.replace_parse_goal(goal)
    }

    pub fn clear_pending_parse_goal(&mut self) {
        self.eval_parse_flags.clear_parse_goal();
    }

    pub(crate) fn set_pending_script_mode(&mut self, global_env_alias: bool) {
        self.eval_parse_flags.set_script_mode(global_env_alias);
    }

    pub(crate) fn clear_pending_script_mode(&mut self) {
        self.eval_parse_flags.clear_script_mode();
    }

    pub(crate) fn take_pending_script_mode(&mut self) -> bool {
        self.eval_parse_flags.take_script_mode()
    }

    pub(crate) fn take_pending_script_global_env_alias(&mut self) -> bool {
        self.eval_parse_flags.take_script_global_env_alias()
    }

    pub(crate) fn set_pending_eval_force_strict(&mut self, force_strict: bool) {
        self.eval_parse_flags.set_force_strict(force_strict);
    }

    pub(crate) fn replace_pending_eval_force_strict(&mut self, force_strict: bool) -> bool {
        self.eval_parse_flags.replace_force_strict(force_strict)
    }

    pub(crate) fn take_pending_eval_force_strict(&mut self) -> bool {
        self.eval_parse_flags.take_force_strict()
    }

    pub(crate) fn set_pending_eval_var_deletable(&mut self, var_deletable: bool) {
        self.eval_parse_flags.set_var_deletable(var_deletable);
    }

    pub(crate) fn replace_pending_eval_var_deletable(&mut self, var_deletable: bool) -> bool {
        self.eval_parse_flags.replace_var_deletable(var_deletable)
    }

    pub(crate) fn take_pending_eval_var_deletable(&mut self) -> bool {
        self.eval_parse_flags.take_var_deletable()
    }
}
