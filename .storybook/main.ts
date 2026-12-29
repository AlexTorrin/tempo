import type { StorybookConfig } from "@storybook/react-vite";
export default {
  framework: "@storybook/react-vite",
  stories: ["../stories/**/*.stories.tsx"],
  viteFinal(config) {
    return { ...config, root: process.cwd() };
  },
} satisfies StorybookConfig;
