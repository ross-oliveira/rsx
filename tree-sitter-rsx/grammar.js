const rust = require("./node_modules/tree-sitter-rust/grammar.js");
module.exports = grammar(rust, {
  name: "rsx",
  conflicts: ($, original) => original.concat([
    [$._type, $.rsx_element],
  ]),
  rules: {
    _expression_except_range: ($, original) => choice(original, $.rsx_element, $.rsx_factory),
    rsx_factory: $ => seq("@", field("factory", $._path), $.rsx_element),
    macro_invocation: ($, original) => choice(original, $.rsx_expression),
    rsx_expression: $ => seq(
      alias(token(prec(2, /rsx\s*!/)), $.rsx_macro),
      choice(...[["{","}"], ["(",")"], ["[","]"]].map(([left,right]) =>
        seq(left, optional(seq("@", field("factory", $._path))), $.rsx_element, right)
      ))
    ),
    rsx_element: $ => seq(
      "<", field("name", $._path), repeat($.rsx_attribute),
      choice("/>", seq(">", repeat(choice($.rsx_element, $._literal, $.block)),
        "</", field("close", $._path), ">"))
    ),
    rsx_attribute: $ => seq(field("name", $.identifier),
      optional(seq("=", field("value", choice($._literal, $.block))))),
  }
});
