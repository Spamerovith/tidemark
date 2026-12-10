//! Everything a UI element can trigger.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    // main menu
    Play,
    Editor,
    Scenarios,
    Continue,
    OpenSettings,
    // map HUD
    Pause,
    ToolSelect,
    ToolPaint,
    ToolWave,
    ToolLayers,
    CloseCard,
    MakeActive,
    Undo,
    Redo,
    // scenarios and play
    CloseScenarios,
    StartScenario(u8),
    CycleDifficulty,
    CycleSpeed,
    /// Choose how many batches a purchase takes.
    BuyStep(u8),
    /// Build on the selected province.
    PlaceAirDefence,
    PlaceSilo,
    /// Nuclear strike on the selected province (second tap fires).
    Strike,
    /// Army orders: 0 attack, 1 defend.
    SetStance(u8),
    CycleBrush,
    KeepPlaying,
    DeclareWar,
    OfferPeace,
    OfferAlliance,
    LeaveAlliance,
    OpenArmy,
    OpenScience,
    ClosePanel,
    Buy(u8),
    /// Start or cancel research of a technology.
    Research(u8),
    ResearchTab(u8),
    SelectTech(u8),
    /// Open the branch of a technology and choose it.
    ShowTech(u8),
    ArmyTab(u8),
    /// Choose a card on the army screen.
    ArmyPick(u8),
    Build(u8),
    // editor
    NewCountry,
    CycleColor,
    Annex,
    Rename,
    /// Editor: forget the chosen country, the next tap picks another.
    PickCountry,
    /// Editor: throw away all changes (second tap confirms).
    ResetMap,
    ExportMap,
    ImportMap,
    ToggleSound,
    // overlays
    Resume,
    /// Ask for a name and keep the game as a separate save.
    Save,
    OpenSaves,
    CloseSaves,
    LoadSave(u16),
    DeleteSave(u16),
    SavesPage(u16),
    ExitToMenu,
    CloseSettings,
    ToggleLabels,
    ToggleProvinceBorders,
    ToggleHints,
    OpenAbout,
    CloseAbout,
    CloseLayers,
    HintNext,
    HintSkip,
    // self-update
    UpdateNow,
    UpdateLater,
    /// Tap on a dimmed backdrop (closes the top overlay).
    Backdrop,
    /// Swallows taps on a panel without doing anything.
    Absorb,
}
