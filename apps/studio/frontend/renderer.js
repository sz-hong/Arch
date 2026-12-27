// A synchronous React host for the seccomp worker. No DOM, filesystem or URLs.
// Handlers stay in the worker. Every request recreates state by replaying actions.
import React from "react"
import * as jsx from "react/jsx-runtime"
import reconciler from "react-reconciler"
import { ConcurrentRoot, DiscreteEventPriority } from "react-reconciler/constants"
import clsx from "clsx"
import { transform } from "sucrase"

export function compile(source) {
  return transform(source, {
    transforms: ["typescript", "jsx", "imports"],
    jsxRuntime: "automatic",
    production: true,
    disableESTransforms: true,
  }).code
}
export function dependency(name, classes) {
  if (name === "react") return React
  if (name === "react/jsx-runtime") return jsx
  if (classes && name === "clsx") return Object.assign(clsx, { clsx })
  throw Error("dependency")
}
function remove(parent, item) {
  const i = parent.children.indexOf(item)
  if (i >= 0) parent.children.splice(i, 1)
}
function insert(parent, item, before) {
  remove(parent, item)
  parent.children.splice(before ? parent.children.indexOf(before) : parent.children.length, 0, item)
}
const noop = () => {}
const no = () => false
const host = reconciler({
  isPrimaryRenderer: true,
  supportsMutation: true,
  supportsPersistence: false,
  supportsHydration: false,
  getRootHostContext: () => ({}),
  getChildHostContext: (c) => c,
  prepareForCommit: () => null,
  resetAfterCommit: noop,
  getPublicInstance: () => null,
  createInstance: (tag, props) => ({ tag, props, children: [] }),
  createTextInstance: (text) => ({ text }),
  appendInitialChild: insert,
  appendChild: insert,
  appendChildToContainer: insert,
  insertBefore: insert,
  insertInContainerBefore: insert,
  removeChild: remove,
  removeChildFromContainer: remove,
  clearContainer: (root) => {
    root.children = []
  },
  commitUpdate: (node, tag, previous, next) => {
    node.props = next
  },
  commitTextUpdate: (node, previous, text) => {
    node.text = text
  },
  finalizeInitialChildren: no,
  shouldSetTextContent: no,
  detachDeletedInstance: noop,
  maySuspendCommit: no,
  maySuspendCommitOnUpdate: no,
  maySuspendCommitInSyncRender: no,
  resolveUpdatePriority: () => DiscreteEventPriority,
  getCurrentUpdatePriority: () => DiscreteEventPriority,
  setCurrentUpdatePriority: noop,
  trackSchedulerEvent: noop,
  resolveEventTimeStamp: () => 0,
  resolveEventType: () => null,
  shouldAttemptEagerTransition: no,
  scheduleTimeout: noop,
  cancelTimeout: noop,
  noTimeout: -1,
  preloadInstance: () => true,
  startSuspendingCommit: noop,
  waitForCommitToBeReady: () => null,
  getSuspendedCommitReason: () => null,
})
export function render(App, actions) {
  const container = { children: [] }
  let failure
  const fail = (e) => {
    failure = e || Error("render")
  }
  const root = host.createContainer(container, ConcurrentRoot, null, false, null, "", fail, fail, fail, null)
  host.updateContainerSync(React.createElement(App), root, null, null)
  host.flushSyncWork()
  const handlers = new Map()
  function visit(n) {
    if (n.text !== undefined) return n.text
    const { className, disabled, onClick, children, "data-action": action, "aria-label": label } = n.props
    if (onClick || action) {
      if (
        typeof onClick !== "function" ||
        !/^[a-zA-Z][\w-]{0,47}$/.test(action) ||
        !action ||
        n.tag !== "button" ||
        handlers.has(action)
      )
        throw Error("action")
      if (!disabled) handlers.set(action, onClick)
    }
    return {
      tag: n.tag,
      ...(className != null && { className }),
      ...(action && { action }),
      ...(label && { label }),
      disabled: !!disabled,
      children: n.children.map(visit),
    }
  }
  function snapshot() {
    if (failure) throw failure
    handlers.clear()
    return container.children.map(visit)
  }
  let tree = snapshot()
  for (const name of actions) {
    const fn = handlers.get(name)
    if (!fn) throw Error("missing action")
    host.flushSyncFromReconciler(() => fn())
    tree = snapshot()
  }
  return tree
}
