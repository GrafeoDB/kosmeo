import type { ReactNode } from "react";
import { CategoryProvider, useOptionalCategories } from "../colour/CategoryProvider.js";
import { BareTheme } from "../theme/ThemeProvider.js";

/**
 * What a view needs around it where the page gives nothing: the default theme and a CategoryProvider of its own, so a
 * view with only nodes and edges draws. A provider the page has is used as it is.
 */
export function ViewDefaults({ children }: { children: ReactNode }) {
  const categories = useOptionalCategories();
  return <BareTheme>{categories ? children : <CategoryProvider>{children}</CategoryProvider>}</BareTheme>;
}
