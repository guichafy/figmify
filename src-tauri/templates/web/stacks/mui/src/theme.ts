import { createTheme } from "@mui/material/styles";
import { project } from "@/project";

const text = "var(--md-sys-color-on-surface, #E3E3E3)";
// A dark brand color alone would be hard to read on the surface.
const brandText = `color-mix(in oklab, ${project.brand} 60%, ${text})`;

/** The brand color comes from `project.ts`. The rest uses the tokens in `styles/theme.css`, or the value after the comma. */
export const theme = createTheme({
  // Needed for colors that are CSS variables.
  cssVariables: { nativeColor: true },
  palette: {
    mode: "dark",
    primary: {
      main: project.brand,
      // Background of a hovered button. The default is darker and can make dark text illegible.
      dark: project.brand,
      contrastText: project.brandForeground,
    },
    background: {
      default: "var(--md-sys-color-surface, #131314)",
      paper: "var(--md-sys-color-surface-container, #1E1F20)",
    },
    text: {
      primary: text,
      secondary: "var(--md-sys-color-on-surface-variant, #C4C7C5)",
    },
    divider: "var(--md-sys-color-outline, #8E918F)",
  },
  shape: { borderRadius: "var(--md-sys-shape-corner-medium, 12px)" },
  typography: {
    fontFamily: "Roboto, system-ui, sans-serif",
    button: { textTransform: "none" },
  },
  components: {
    MuiButton: {
      styleOverrides: {
        root: {
          variants: [
            { props: { variant: "outlined", color: "primary" }, style: { color: brandText } },
            { props: { variant: "text", color: "primary" }, style: { color: brandText } },
          ],
        },
      },
    },
  },
});
