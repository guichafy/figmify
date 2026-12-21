import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "./Button";

const meta = { title: "Acme/Button", component: Button } satisfies Meta<typeof Button>;
export default meta;

export const Primary: StoryObj<typeof meta> = { args: { children: "Criar projeto" } };
export const Disabled: StoryObj<typeof meta> = { args: { children: "Criar projeto", disabled: true } };
