import { createTheme } from "@mui/material/styles";
import { project } from "@/project";

const text = "var(--md-sys-color-on-surface, #E3E3E3)";
const error = "var(--md-sys-color-error, #F2B8B5)";
const surface = "var(--md-sys-color-surface, #131314)";
const brand = `var(--brand, ${project.brand})`;
const onBrand = `var(--brand-foreground, ${project.brandForeground})`;
// Only a hint of the brand color, because links and controls in a dark brand would vanish on the surface.
const brandTone = `color-mix(in oklab, ${brand} var(--brand-tone-share, 30%), ${text})`;

const brandFill = { color: onBrand, backgroundColor: brand };
// Hover and focus keep the fill: the defaults use the palette, where the text of the brand may be illegible.
const filled = { ...brandFill, "&:hover, &.Mui-focusVisible": brandFill };

/**
 * Colors and sizes come from the tokens in `styles/theme.css`, or are the value after the comma. Filled buttons and chips
 * use the brand color as it is, and `primary` is a legible tone of it.
 */
export const theme = createTheme({
  // Needed for colors that are CSS variables.
  cssVariables: { nativeColor: true },
  palette: {
    mode: "dark",
    primary: { main: brandTone, dark: brandTone, contrastText: surface },
    error: { main: error, dark: error, contrastText: "var(--md-sys-color-on-error, #601410)" },
    background: {
      default: surface,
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
        root: { variants: [{ props: { variant: "contained", color: "primary" }, style: filled }] },
      },
    },
    MuiFab: {
      styleOverrides: { root: { variants: [{ props: { color: "primary" }, style: filled }] } },
    },
    MuiChip: {
      styleOverrides: {
        root: {
          variants: [
            {
              props: { variant: "filled", color: "primary" },
              style: { ...filled, "& .MuiChip-deleteIcon, & .MuiChip-deleteIcon:hover": { color: "inherit" } },
            },
          ],
        },
      },
    },
    MuiPaper: {
      // The default lightens raised surfaces, such as dialogs, and makes their texts harder to read.
      styleOverrides: { root: { backgroundImage: "none" } },
    },
    MuiInputBase: {
      styleOverrides: { input: { "&::placeholder": { opacity: 0.7 } } },
    },
  },
});
