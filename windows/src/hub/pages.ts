// The voice and dictation pages of the Control Centre, by id (settings/main.ts
// draws Groovy's own pages).

import type { FlowPageRenderer, PageId } from "./shell";
import { dictationPage } from "./pages/dictation";
import { notesPage } from "./pages/notes";
import { insightsPage } from "./pages/insights";
import { dictionaryPage, snippetsPage } from "./pages/words";
import { stylesPage } from "./pages/styles";
import { flowSettingsPage } from "./pages/flowsettings";
import { listeningPage, speakingPage } from "./pages/voice";
import { homePage } from "./pages/home";
import { speechSetupPage } from "./pages/speechsetup";

export const FLOW_PAGE_RENDERERS: Partial<Record<PageId, FlowPageRenderer>> = {
  dictation: dictationPage,
  notes: notesPage,
  insights: insightsPage,
  dictionary: dictionaryPage,
  snippets: snippetsPage,
  styles: stylesPage,
  flowsettings: flowSettingsPage,
  home: homePage,
  listening: listeningPage,
  speaking: speakingPage,
  // Loaded on its first visit only (owner, 2 Dec: lazy-load everything here).
  skills: (page, ctx) => import("./pages/skills").then((m) => m.skillsPage(page, ctx)),
  speechsetup: speechSetupPage,
};
