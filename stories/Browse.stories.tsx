import type { Meta, StoryObj } from "@storybook/react-vite";
import { Games } from "../apps/desktop/src/pages/games";
import { idleCoach } from "./coach";
import "../apps/desktop/src/app/style.css";

const library = {
  coach: idleCoach,
  refreshing: "",
  statusFailed: false,
  reply: {
    progress: {
      pending: "1",
      nodes: null,
      running: false,
      failed: false,
      syncing: false,
      sync_failed: false,
    },
    accounts: [
      {
        site: "Lichess" as const,
        id: "1",
        username: "A_long_public_username_for_narrow_screens",
        white: "0",
        black: "0",
        minutes: 15,
      },
    ],
    offline: true,
    account_result: null,
    request: "story",
    session: "story",
    revision: "1",
    games: "1",
    studies: "0",
    notice: "Ready" as const,
    rows: [],
    exported: null,
    backups: [],
    collections: ["Избранные партии"],
    entries: [
      {
        id: "1",
        collections: ["Избранные партии"],
        white: "Игрок с очень длинным именем и фамилией",
        black: "<script>Imported text is not executable</script>",
        date: "2026.01.01",
        result: "1-0",
        study: false,
        ambiguous: true,
      },
    ],
    next: null,
    board: { revision: "0", notice: "Ready" as const, view: null },
  },
  lanes: {
    board: { pending: false, failure: "" },
    library: { pending: false, failure: "" },
    accounts: { pending: false, failure: "" },
  },
  kind: "Pgn" as const,
  report: "",
  query: {
    player: "",
    kind: "All" as const,
    result: null,
    before: null,
    collection: null,
  },
  act: () => undefined,
  backup: () => undefined,
  search: () => undefined,
  board: () => undefined,
  refreshBoard: () => undefined,
  retryAccount: () => undefined,
  choose: () => Promise.resolve(),
  submit: () => undefined,
  file: undefined,
  remove: () => undefined,
  changeKind: () => undefined,
  draft: "",
  edit: () => undefined,
};

const meta = {
  title: "Library/Browse",
  component: Games,
  args: { library },
  parameters: { layout: "fullscreen" },
  decorators: [
    (Story, { parameters }) => (
      <div className={parameters.dark ? "shell dark" : "shell"}>
        <main>
          <Story />
        </main>
      </div>
    ),
  ],
} satisfies Meta<typeof Games>;
export default meta;
type Story = StoryObj<typeof meta>;
export const Light: Story = {};
export const Dark: Story = { parameters: { dark: true } };
export const Narrow: Story = {
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 360 }}>
        <Story />
      </div>
    ),
  ],
};
export const Loading: Story = {
  args: {
    library: {
      ...library,
      lanes: { ...library.lanes, library: { pending: true, failure: "" } },
    },
  },
};
export const Refreshing: Story = {
  args: {
    library: {
      ...library,
      reply: { ...library.reply, offline: false },
      refreshing: library.reply.accounts[0].username,
      lanes: { ...library.lanes, accounts: { pending: true, failure: "" } },
    },
  },
};
export const Failure: Story = {
  args: {
    library: {
      ...library,
      lanes: {
        ...library.lanes,
        library: {
          pending: false,
          failure: "Библиотека недоступна. Введённые данные сохранены в форме.",
        },
      },
    },
  },
};
export const Empty: Story = {
  args: { library: { ...library, reply: { ...library.reply, entries: [] } } },
};
