// Starlight route middleware (astro.config.mjs's routeMiddleware): unique titles for the API reference's generated pages,
// whose own are "Overview" (the reference's front page and each tag's page) or a retired route's shared summary. Search
// engines and the SEO check (scripts/check-seo.mjs) want each page's title to be its own.
import { defineRouteMiddleware } from "@astrojs/starlight/route-data";

const API = "/docs/api/v1/";

export const onRequest = defineRouteMiddleware((context) => {
  const path = context.url.pathname;
  if (!path.startsWith(API)) return;
  const route = context.locals.starlightRoute;
  const was = route.entry.data.title;
  const tag = path.match(/\/operations\/tags\/([^/]+)\/$/)?.[1];
  const operation = path.match(/\/operations\/([^/]+)\/$/)?.[1];
  let title: string | undefined;
  if (path === API) title = "API reference";
  else if (tag) title = `${tag.charAt(0).toUpperCase()}${tag.slice(1)} API`;
  else if (operation && was.startsWith("Retired:")) title = `${operation}: ${was}`;
  if (!title) return;
  route.entry.data.title = title;
  for (const item of route.head) {
    if (item.tag === "title") item.content = item.content?.replace(was, title);
    if (item.tag === "meta" && item.attrs?.property === "og:title") item.attrs.content = title;
  }
});
