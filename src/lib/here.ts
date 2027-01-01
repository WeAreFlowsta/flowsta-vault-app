/**
 * Whether the page at `href` is the one that is open. The window starts at
 * an address with no path at all, and the router keeps it that way until
 * the first move to another page: that is Home too.
 */
export const isHere = (pathname: string, href: string): boolean => (href === "/" ? pathname === "/" || pathname === "" : pathname.startsWith(href));
