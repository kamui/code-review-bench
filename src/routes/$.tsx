import { createFileRoute } from '@tanstack/react-router'
import { NotFound } from '../components/SiteHeader'

// Matches any address the site doesn't have. GitHub Pages serves it as the prerendered 404.html,
// so the saved page and the browser must resolve to this same route.
export const Route = createFileRoute('/$')({ component: NotFound })
