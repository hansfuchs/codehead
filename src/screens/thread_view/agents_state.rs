use super::{AgentsFocus, Color, HashMap, Rect, chat};

pub(super) struct AgentState {
    pub(super) roster: Vec<crate::domain::agents::Agent>,
    pub(super) members: Vec<String>,
    /// The thread's space: the @ list shows the agents it reaches (`reach`).
    pub(super) space: Option<String>,
    pub(super) colors: chat::Colors,
    pub(super) names: Vec<(String, Color)>,
    /// Agents of the roster: (name, usage key), for the limit fallbacks.
    pub(super) harness_of: Vec<(String, String)>,
    /// Agents of the roster: (name, harness/model), for the stream's boxes and hints.
    pub(super) models: Vec<(String, String)>,
    /// Per roster agent: sprite, effort label of its card (read on roster change, not per frame).
    pub(super) profiles: HashMap<String, (crate::domain::sprites::Sprite, String)>,
    /// Agents box order: members, the last @named first (members[0] stays the lead).
    pub(super) order: Vec<String>,
    /// Agents @named before they joined: they join at the front.
    pub(super) front: Vec<String>,
    /// Spawns under way, by agent.
    pub(super) spawns: HashMap<String, crate::domain::avatar::Spawn>,
    /// The sprite slots of the last draw (agent, its 7x4 rect): who is in view, where a spawn goes.
    pub(super) slots: std::cell::RefCell<Vec<(String, Rect)>>,
    /// The sequence lines of the cards of the last draw (agent, its rect): a click opens its sequence box.
    pub(super) sequence_slots: std::cell::RefCell<Vec<(String, Rect)>>,
    /// The cards of the last draw (agent, sprite + text): a click opens the agent's menu.
    pub(super) cards: std::cell::RefCell<Vec<(String, Rect)>>,
    /// The rows of the agent's menu as drawn (rect, row): a click runs the row.
    pub(super) menu_rows: Vec<(Rect, usize)>,
    /// tab: the agents box has the keys (None: the prompt or a view).
    pub(super) agents_focus: Option<AgentsFocus>,
    /// The region that had the keys before the agents box: esc gives them back.
    pub(super) before: Option<super::Region>,
    /// The next sent message goes to this agent (its sequence waits) and the @named ones, not the
    /// default.
    pub(super) reply_to: Option<String>,
    /// The agents of the menu's agent rows, as the menu opened (ids stay valid after a join).
    pub(super) menu_agents: Vec<String>,
    /// Members the owner let out of this thread's sandbox (`>sandbox`): their cards say so.
    pub(super) outside: Vec<String>,
    /// The spaces (0 in tests): the bar's chip, the walls' texts, the subscription ask.
    pub(super) spaces: Vec<crate::domain::spaces::Space>,
    /// The ask after a spawn refused for 0 subscription in the thread's space.
    pub(super) space_ask: Option<chat::Ask>,
}

impl AgentState {
    pub(super) fn new() -> Self {
        Self {
            roster: Vec::new(),
            members: Vec::new(),
            space: None,
            colors: HashMap::new(),
            names: Vec::new(),
            harness_of: Vec::new(),
            models: Vec::new(),
            profiles: HashMap::new(),
            order: Vec::new(),
            front: Vec::new(),
            spawns: HashMap::new(),
            slots: std::cell::RefCell::new(Vec::new()),
            sequence_slots: std::cell::RefCell::new(Vec::new()),
            cards: std::cell::RefCell::new(Vec::new()),
            menu_rows: Vec::new(),
            agents_focus: None,
            before: None,
            reply_to: None,
            menu_agents: Vec::new(),
            outside: Vec::new(),
            spaces: Vec::new(),
            space_ask: None,
        }
    }

    /// The agents the @ list shows: members, and those that work in the thread's space or in
    /// any space.
    pub(super) fn reach(&self) -> Vec<crate::domain::agents::Agent> {
        self.roster
            .iter()
            .filter(|agent| {
                self.members.contains(&agent.name)
                    || crate::domain::spaces::meet(agent.space.as_deref(), self.space.as_deref())
            })
            .cloned()
            .collect()
    }
}
