import type { Meta, StoryObj } from "@storybook/react-vite";
import { Board } from "../apps/desktop/src/pages/games";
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
            <Story />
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
