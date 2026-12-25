import Box from "@mui/material/Box";
import Container from "@mui/material/Container";
import List from "@mui/material/List";
import ListItem from "@mui/material/ListItem";
import ListItemText from "@mui/material/ListItemText";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { Examples } from "@/components/Examples";
import { useExampleItems } from "@/lib/exampleItems";
import { project } from "@/project";

export default function App() {
  return (
    <Container component="main" maxWidth="md" sx={{ py: 8 }}>
      <Stack spacing={5}>
        <header>
          <Typography variant="body2" color="textSecondary">
            {project.designSystem}
          </Typography>
          <Typography variant="h3" component="h1" sx={{ overflowWrap: "anywhere" }}>
            {project.name}
          </Typography>
        </header>

        <Examples />

        <section id="dados">
          <Typography variant="h6" component="h2">
            Dados de exemplo
          </Typography>
          <Typography color="textSecondary" sx={{ mb: 2 }}>
            Esta lista vem de <code>GET /api/exemplo</code>. Durante o desenvolvimento, quem
            responde é <code>src/mocks/handlers.ts</code>.
          </Typography>
          <ExampleList />
        </section>

        <Box component="section" sx={{ borderLeft: 4, borderColor: "primary.main", pl: 2 }}>
          <Typography variant="h6" component="h2">
            Próximo passo
          </Typography>
          <Typography color="textSecondary">
            Volte ao Canvas e clique em <strong>Implementar</strong> para transformar uma tela em
            código. Esta página fica em <code>src/App.tsx</code> e pode ser substituída.
          </Typography>
        </Box>
      </Stack>
    </Container>
  );
}

function ExampleList() {
  const result = useExampleItems();
  if (result.status === "loading") return <Typography role="status">Carregando…</Typography>;
  if (result.status === "error") {
    return <Typography role="alert">Não foi possível carregar os itens.</Typography>;
  }
  if (result.items.length === 0) return <Typography>Nenhum item por enquanto.</Typography>;
  return (
    <Paper variant="outlined">
      <List>
        {result.items.map((item) => (
          <ListItem key={item.id}>
            <ListItemText primary={item.name} secondary={item.description} />
          </ListItem>
        ))}
      </List>
    </Paper>
  );
}
