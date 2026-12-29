import type { Meta, StoryObj } from "@storybook/react-vite";
import { EmptyLibrary } from "../apps/desktop/src/app/EmptyLibrary";
import "../apps/desktop/src/app/style.css";

const meta = {
  title: "Library/Empty",
  component: EmptyLibrary,
  parameters: { layout: "fullscreen" },
  decorators: [
    (Story, { parameters }) => (
      <div className={parameters.dark ? "shell dark" : "shell"}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof EmptyLibrary>;
export default meta;
type Story = StoryObj<typeof meta>;
export const Light: Story = {};
export const Dark: Story = { parameters: { dark: true } };
export const LongRussian: Story = {
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 360, margin: "auto" }}>
        <Story />
      </div>
    ),
  ],
  args: {
    description:
      "Здесь появятся ваши сохранённые шахматные партии, которые вы сможете пересматривать и разбирать в удобное время.",
  },
};
