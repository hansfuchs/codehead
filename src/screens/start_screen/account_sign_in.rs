//! An agent saved on a subscription account with 0 login: the account's browser sign-in runs
//! in the plain terminal right after the save (`codehead account add`), then back to the list.

use super::{App, Suspend};
use crate::engine::accounts;

impl App {
    /// An agent was saved on LOGIN (`codex@work`): an account with 0 login → its sign-in.
    pub(super) fn sign_in_if_new(&mut self, login: &str) {
        let choice = crate::domain::agents::split_harness(login);
        let (Some(account), Some(provider)) = (choice.account, accounts::provider(&choice.harness)) else {
            return;
        };

        if !accounts::signed_in(provider, &account) {
            self.suspend = Some(Suspend::SignIn {
                provider: provider.to_string(),
                name: account,
            });
        }
    }

    /// The sign-in of account NAME of PROVIDER ended with RESULT: a toast says what came of it.
    pub(crate) fn account_sign_in_ended(&mut self, provider: &str, name: &str, result: Result<bool, String>) {
        if let Some(settings) = self.settings.as_mut() {
            settings.spaces.sign_in_ended(provider, name, result.clone().err());
        }

        if accounts::signed_in(provider, name) {
            self.toast(format!("{provider} account {name} signed in"), false);
            return;
        }

        let cause = result.err().unwrap_or_else(|| "0 login".into());

        self.toast(
            format!(
                "{provider} account {name}: {cause} · {}",
                accounts::sign_in_hint(provider, name)
            ),
            true,
        );
    }
}
