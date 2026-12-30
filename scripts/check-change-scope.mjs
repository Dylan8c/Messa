import { changedFiles, changeScope, hostScopes, platformScope, rustDiff, rustTestPackages } from "./lib/change-scope.mjs";
import { gitIn } from "./lib/release-pr.mjs";

// bun scripts/check-change-scope.mjs <range>     e.g. base...head
// Prints the files, then `scope=`, `platform=`, `frontend=`, `rust=`,
// `desktop_matrix=` and `rust_packages=` lines for CI, which treats a failed
// run as a change that needs every check.
const [range] = process.argv.slice(2);
if (!range) {
  console.error("用法：bun scripts/check-change-scope.mjs <range>");
  process.exit(2);
}
const files = changedFiles(gitIn(process.cwd()), range);
for (const file of files) console.log(`  ${JSON.stringify(file)}`);
const { scope } = changeScope(files);
const platform = platformScope(files, rustDiff(gitIn(process.cwd()), range));
const { frontend, rust, desktopMatrix } = hostScopes(files);
const packages = rustTestPackages(files);
const rustPackages = packages.length === 0 ? "none" : packages.join(",");
console.log(
  `scope=${scope}\nplatform=${platform}\n` +
    `frontend=${frontend}\nrust=${rust}\ndesktop_matrix=${desktopMatrix}\nrust_packages=${rustPackages}`,
);
