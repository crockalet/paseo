module.exports = {
  dependency: {
    platforms: {
      desktop: {
        crate: "paseo-terminal-gpui",
        componentCodegenPackage: "paseo-terminal-gpui",
        hostComponents: [{ name: "PaseoTerminal" }, { name: "PaseoTerminalInput" }],
      },
    },
  },
};
