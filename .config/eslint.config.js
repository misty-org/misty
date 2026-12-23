import { readdirSync } from "node:fs";
import js from "@eslint/js";
import globals from "globals";
import reactHooks from "eslint-plugin-react-hooks";
import tseslint from "typescript-eslint";

const REFACTOR = "error";

const restrict = (groups) => [
  REFACTOR,
  {
    patterns: groups.map((entry) =>
      Array.isArray(entry) ? { group: entry[0], message: entry[1] } : entry,
    ),
  },
];

const FEATURE_INTERNALS_MESSAGE =
  "Import a feature through its public entrypoint, not its internals.";

const FEATURE_INTERNALS = [["@/features/*/*/*"], FEATURE_INTERNALS_MESSAGE];

const features = readdirSync(new URL("../desktop/src/features", import.meta.url), { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name);

const RELATIVE_PARENT = {
  regex: "^\\.\\./",
  message: "Import from another folder with @/, never a trail of ../.",
};

const noNestedComponentRule = {
  meta: {
    type: "problem",
    docs: { description: "Forbid component definitions nested inside another function" },
    schema: [],
    messages: {
      nested:
        "'{{name}}' is a component declared inside another function, so it remounts on every render. Move it to module level and pass what it needs as props.",
    },
  },
  create(context) {
    const isComponentName = (name) => /^[A-Z]/.test(name);
    const insideFunction = (node) => {
      for (let parent = node.parent; parent; parent = parent.parent) {
        if (
          parent.type === "FunctionDeclaration" ||
          parent.type === "FunctionExpression" ||
          parent.type === "ArrowFunctionExpression"
        )
          return true;
      }
      return false;
    };
    return {
      FunctionDeclaration(node) {
        if (node.id && isComponentName(node.id.name) && insideFunction(node))
          context.report({ node: node.id, messageId: "nested", data: { name: node.id.name } });
      },
      VariableDeclarator(node) {
        const init = node.init;
        if (
          node.id.type === "Identifier" &&
          isComponentName(node.id.name) &&
          init &&
          (init.type === "ArrowFunctionExpression" || init.type === "FunctionExpression") &&
          insideFunction(node)
        )
          context.report({ node: node.id, messageId: "nested", data: { name: node.id.name } });
      },
    };
  },
};

const sharedUiPlugin = {
  rules: {
    "no-nested-component": noNestedComponentRule,
  },
};

export default tseslint.config(
  {
    ignores: [
      "**/node_modules/**",
      "**/dist/**",
      "**/.output/**",
      "vendor/**",
      "desktop/src-tauri/**",
      ".config/**",
      "docs/**",
      "tasks/**",
      "*.config.js",
      "*.config.ts",
      "**/*.min.js",
    ],
  },

  js.configs.recommended,
  ...tseslint.configs.recommended,

  {
    files: ["**/*.{ts,tsx}"],
    languageOptions: {
      ecmaVersion: 2022,
      sourceType: "module",
      globals: { ...globals.browser, ...globals.es2021 },
    },
    plugins: {
      "react-hooks": reactHooks,
      "shared-ui": sharedUiPlugin,
    },
    rules: {
      ...reactHooks.configs.recommended.rules,

      "no-undef": "off",

      "@typescript-eslint/no-explicit-any": REFACTOR,
      "@typescript-eslint/no-unused-vars": [
        REFACTOR,
        { argsIgnorePattern: "^_", varsIgnorePattern: "^_", caughtErrorsIgnorePattern: "^_" },
      ],
      "@typescript-eslint/consistent-type-imports": [
        REFACTOR,
        { prefer: "type-imports", fixStyle: "separate-type-imports" },
      ],
      "react-hooks/exhaustive-deps": REFACTOR,

      "no-empty": ["error", { allowEmptyCatch: true }],

      "shared-ui/no-nested-component": "error",
    },
  },

  {
    files: ["desktop/src/shared/**/*.{ts,tsx}"],
    rules: {
      "no-restricted-imports": restrict([
        [
          ["@/api/*", "@/desktop/*", "@/mobile/*", "@/overlay/*", "@/routing/*", "@/setup/*", "@/features/*", "@/native/*"],
          "shared/ must not depend on any layer above it.",
        ],
        RELATIVE_PARENT,
      ]),
    },
  },
  {
    files: ["desktop/src/api/**/*.{ts,tsx}"],
    rules: {
      "no-restricted-imports": restrict([
        [
          ["@/desktop/*", "@/mobile/*", "@/overlay/*", "@/routing/*", "@/setup/*", "@/features/*"],
          "api/ must not depend on application or features.",
        ],
        RELATIVE_PARENT,
      ]),
    },
  },
  {
    files: ["desktop/src/native/**/*.{ts,tsx}"],
    rules: {
      "no-restricted-imports": restrict([
        [
          ["@/api/*", "@/desktop/*", "@/mobile/*", "@/overlay/*", "@/routing/*", "@/setup/*", "@/features/*"],
          "native/ must not depend on application layers.",
        ],
        RELATIVE_PARENT,
      ]),
    },
  },
  ...features.map((feature) => ({
    files: [`desktop/src/features/${feature}/**/*.{ts,tsx}`],
    rules: {
      "no-restricted-imports": restrict([
        [
          ["@/desktop/*", "@/mobile/*", "@/overlay/*", "@/routing/*", "@/setup/*"],
          "features/ must not import from desktop, mobile, overlay, routing or setup.",
        ],
        [
          features.filter((other) => other !== feature).map((other) => `@/features/${other}/*/*`),
          FEATURE_INTERNALS_MESSAGE,
        ],
        RELATIVE_PARENT,
      ]),
    },
  })),
  {
    files: ["desktop/src/desktop/**/*.{ts,tsx}"],
    rules: {
      "no-restricted-imports": restrict([
        [["@/mobile/*"], "desktop/ must not import from mobile/."],
        FEATURE_INTERNALS,
        RELATIVE_PARENT,
      ]),
    },
  },
  {
    files: ["desktop/src/mobile/**/*.{ts,tsx}"],
    rules: {
      "no-restricted-imports": restrict([
        [["@/desktop/*"], "mobile/ must not import from desktop/."],
        FEATURE_INTERNALS,
        RELATIVE_PARENT,
      ]),
    },
  },
  {
    files: ["desktop/src/{overlay,routing,setup,shell,dev}/**/*.{ts,tsx}"],
    rules: {
      "no-restricted-imports": restrict([FEATURE_INTERNALS, RELATIVE_PARENT]),
    },
  },

  {
    files: ["desktop/src/**/*.{ts,tsx}"],
    ignores: [
      "desktop/src/api/**",
      "desktop/src/features/*/api/**",
      "desktop/src/features/*/*/api/**",
      "desktop/src/features/*/*/*/api/**",
      "desktop/src/tests/**",
      "desktop/src/**/*.test.{ts,tsx}",
    ],
    rules: {
      "no-restricted-globals": [
        REFACTOR,
        {
          name: "fetch",
          message:
            "Network access belongs in desktop/src/api/ or a feature's api/ folder. Stores hold state, not HTTP.",
        },
      ],
    },
  },

  {
    files: [
      "desktop/src/**/*.test.{ts,tsx}",
      "desktop/src/**/*.testFixtures.{ts,tsx}",
      "desktop/src/**/*.test_fixtures.ts",
      "desktop/src/tests/**/*.{ts,tsx}",
    ],
    languageOptions: { globals: { ...globals.node, ...globals.browser } },
    rules: {
      "@typescript-eslint/no-explicit-any": "off",
      "no-restricted-imports": "off",
      "shared-ui/no-nested-component": "off",
    },
  },

  {
    files: ["**/*.{js,mjs,cjs}"],
    languageOptions: { globals: { ...globals.node } },
  },
);
