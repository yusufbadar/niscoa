/**
 * The 24px bar at the bottom of the app. It states the one thing known without
 * asking the node: the network status, in the same words as the landing page
 * footer and the docs pages, and nowhere else in the app. Live items (node
 * height, feed state) are added by the pages that own them.
 */
export function StatusBar() {
  return (
    <footer className="shell-status">
      <span className="shell-status__item">Devnet preview. Test assets only. Not audited.</span>
    </footer>
  );
}
