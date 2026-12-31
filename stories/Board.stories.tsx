import type { Meta, StoryObj } from "@storybook/react-vite";
import { Board } from "../apps/desktop/src/pages/games";
import { StockfishSession } from "../apps/desktop/src/features/stockfish";
import { idleCoach } from "./coach";
import { rootView } from "../apps/desktop/tests/fixtures/workspace";
import "../apps/desktop/src/app/style.css";

const meta = {
  title: "Library/Board",
  component: Board,
  args: {
    coach: idleCoach,
    state: { revision: rootView.revision, notice: "Ready", view: rootView },
    pending: false,
    unavailable: false,
    act: () => undefined,
    refresh: () => undefined,
  },
  parameters: { layout: "fullscreen" },
  decorators: [
    (Story, { parameters }) => (
      <div className={parameters.dark ? "shell dark" : "shell"}>
        <main>
          <div className="games">
            <StockfishSession openSettings={() => undefined}>
              <Story />
            </StockfishSession>
          </div>
        </main>
      </div>
    ),
  ],
} satisfies Meta<typeof Board>;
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
export const Loading: Story = { args: { pending: true } };
export const Illegal: Story = {
  args: {
    state: { revision: rootView.revision, notice: "Illegal", view: rootView },
  },
};
export const Conflict: Story = {
  args: {
    state: { revision: rootView.revision, notice: "Conflict", view: rootView },
  },
};
export const Unavailable: Story = { args: { unavailable: true } };
export const Temporary: Story = {
  args: {
    state: {
      revision: "0",
      notice: "Ready",
      view: {
        ...rootView,
        temporary: true,
        revision: "0",
        game: "",
        record: "",
        label: "",
        comments: "",
        node: "t:0",
        children: [],
        path: [{ node: "t:0", ply: 0, san: null, hypothesis: false }],
      },
    },
    coachPanel: (
      <p>
        Сохраните как партию и откройте её из библиотеки для Stockfish и
        тренера.
      </p>
    ),
  },
};
export const TemporaryDark: Story = {
  ...Temporary,
  parameters: { dark: true },
};
export const TemporaryNarrow: Story = {
  ...Temporary,
  decorators: Narrow.decorators,
};
export const Preview: Story = {
  args: {
    coach: {
      ...idleCoach,
      active: {
        request: 1,
        revision: rootView.revision,
        card: {
          overlay: "1",
          run: "18",
          length: 2,
          san: "e4",
          uci: "e2e4",
          compare: null,
          predict: false,
        },
      },
    },
  },
};
export const PreviewDark: Story = {
  ...Preview,
  parameters: { dark: true },
};
export const PreviewNarrow: Story = {
  ...Preview,
  decorators: Narrow.decorators,
};
