import type { Meta, StoryObj } from "@storybook/react-vite";
import { LaranjaKpiCard } from "./LaranjaKpiCard";

const meta = { title: "Banco Laranja/LaranjaKpiCard", component: LaranjaKpiCard } satisfies Meta<typeof LaranjaKpiCard>;
export default meta;

export const Default: StoryObj<typeof meta> = {
  args: { label: "Receita", value: "R$ 24.890,50", change: "+12,4%" },
};
