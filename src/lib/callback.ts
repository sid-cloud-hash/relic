/**
 * A function type whose parameter names are written as a labelled tuple, e.g.
 * `Callback<[progress: ScanProgressDto]>` or `Callback<[item: T, index: number], ReactNode>`.
 *
 * ESLint's core `no-unused-vars` (run by Codacy) reports the parameter names of
 * inline function types such as `(progress: ScanProgressDto) => void` as unused
 * variables. Routing every callback type through this alias keeps the names
 * readable while leaving that false positive in exactly one place.
 */
// eslint-disable-next-line no-unused-vars -- a function type's parameters are not variables
export type Callback<Args extends unknown[], Result = void> = (...args: Args) => Result;
