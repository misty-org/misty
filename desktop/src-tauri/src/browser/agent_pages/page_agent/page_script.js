(() => {
  // ../../node_modules/dom-accessibility-api/dist/polyfills/array.from.mjs
  var toStr = Object.prototype.toString;
  function isCallable(fn) {
    return typeof fn == "function" || toStr.call(fn) === "[object Function]";
  }
  function toInteger(value) {
    var number = Number(value);
    return isNaN(number) ? 0 : number === 0 || !isFinite(number) ? number : (number > 0 ? 1 : -1) * Math.floor(Math.abs(number));
  }
  var maxSafeInteger = Math.pow(2, 53) - 1;
  function toLength(value) {
    var len = toInteger(value);
    return Math.min(Math.max(len, 0), maxSafeInteger);
  }
  function arrayFrom(arrayLike, mapFn) {
    var C = Array, items = Object(arrayLike);
    if (arrayLike == null)
      throw new TypeError("Array.from requires an array-like object - not null or undefined");
    if (typeof mapFn < "u" && !isCallable(mapFn))
      throw new TypeError("Array.from: when provided, the second argument must be a function");
    for (var len = toLength(items.length), A = isCallable(C) ? Object(new C(len)) : new Array(len), k = 0, kValue; k < len; )
      kValue = items[k], mapFn ? A[k] = mapFn(kValue, k) : A[k] = kValue, k += 1;
    return A.length = len, A;
  }

  // ../../node_modules/dom-accessibility-api/dist/polyfills/SetLike.mjs
  function _typeof(obj) {
    "@babel/helpers - typeof";
    return _typeof = typeof Symbol == "function" && typeof Symbol.iterator == "symbol" ? function(obj2) {
      return typeof obj2;
    } : function(obj2) {
      return obj2 && typeof Symbol == "function" && obj2.constructor === Symbol && obj2 !== Symbol.prototype ? "symbol" : typeof obj2;
    }, _typeof(obj);
  }
  function _classCallCheck(instance, Constructor) {
    if (!(instance instanceof Constructor))
      throw new TypeError("Cannot call a class as a function");
  }
  function _defineProperties(target2, props) {
    for (var i = 0; i < props.length; i++) {
      var descriptor = props[i];
      descriptor.enumerable = descriptor.enumerable || !1, descriptor.configurable = !0, "value" in descriptor && (descriptor.writable = !0), Object.defineProperty(target2, _toPropertyKey(descriptor.key), descriptor);
    }
  }
  function _createClass(Constructor, protoProps, staticProps) {
    return protoProps && _defineProperties(Constructor.prototype, protoProps), staticProps && _defineProperties(Constructor, staticProps), Object.defineProperty(Constructor, "prototype", { writable: !1 }), Constructor;
  }
  function _defineProperty(obj, key, value) {
    return key = _toPropertyKey(key), key in obj ? Object.defineProperty(obj, key, { value, enumerable: !0, configurable: !0, writable: !0 }) : obj[key] = value, obj;
  }
  function _toPropertyKey(arg) {
    var key = _toPrimitive(arg, "string");
    return _typeof(key) === "symbol" ? key : String(key);
  }
  function _toPrimitive(input, hint) {
    if (_typeof(input) !== "object" || input === null) return input;
    var prim = input[Symbol.toPrimitive];
    if (prim !== void 0) {
      var res = prim.call(input, hint || "default");
      if (_typeof(res) !== "object") return res;
      throw new TypeError("@@toPrimitive must return a primitive value.");
    }
    return (hint === "string" ? String : Number)(input);
  }
  var SetLike = /* @__PURE__ */ (function() {
    function SetLike2() {
      var items = arguments.length > 0 && arguments[0] !== void 0 ? arguments[0] : [];
      _classCallCheck(this, SetLike2), _defineProperty(this, "items", void 0), this.items = items;
    }
    return _createClass(SetLike2, [{
      key: "add",
      value: function(value) {
        return this.has(value) === !1 && this.items.push(value), this;
      }
    }, {
      key: "clear",
      value: function() {
        this.items = [];
      }
    }, {
      key: "delete",
      value: function(value) {
        var previousLength = this.items.length;
        return this.items = this.items.filter(function(item) {
          return item !== value;
        }), previousLength !== this.items.length;
      }
    }, {
      key: "forEach",
      value: function(callbackfn) {
        var _this = this;
        this.items.forEach(function(item) {
          callbackfn(item, item, _this);
        });
      }
    }, {
      key: "has",
      value: function(value) {
        return this.items.indexOf(value) !== -1;
      }
    }, {
      key: "size",
      get: function() {
        return this.items.length;
      }
    }]), SetLike2;
  })(), SetLike_default = typeof Set > "u" ? Set : SetLike;

  // ../../node_modules/dom-accessibility-api/dist/getRole.mjs
  function getLocalName(element) {
    var _element$localName;
    return (
      // eslint-disable-next-line no-restricted-properties -- actual guard for environments without localName
      (_element$localName = element.localName) !== null && _element$localName !== void 0 ? _element$localName : (
        // eslint-disable-next-line no-restricted-properties -- required for the fallback
        element.tagName.toLowerCase()
      )
    );
  }
  var localNameToRoleMappings = {
    article: "article",
    aside: "complementary",
    button: "button",
    datalist: "listbox",
    dd: "definition",
    details: "group",
    dialog: "dialog",
    dt: "term",
    fieldset: "group",
    figure: "figure",
    // WARNING: Only with an accessible name
    form: "form",
    footer: "contentinfo",
    h1: "heading",
    h2: "heading",
    h3: "heading",
    h4: "heading",
    h5: "heading",
    h6: "heading",
    header: "banner",
    hr: "separator",
    html: "document",
    legend: "legend",
    li: "listitem",
    math: "math",
    main: "main",
    menu: "list",
    nav: "navigation",
    ol: "list",
    optgroup: "group",
    // WARNING: Only in certain context
    option: "option",
    output: "status",
    progress: "progressbar",
    // WARNING: Only with an accessible name
    section: "region",
    summary: "button",
    table: "table",
    tbody: "rowgroup",
    textarea: "textbox",
    tfoot: "rowgroup",
    // WARNING: Only in certain context
    td: "cell",
    th: "columnheader",
    thead: "rowgroup",
    tr: "row",
    ul: "list"
  }, prohibitedAttributes = {
    caption: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"]),
    code: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"]),
    deletion: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"]),
    emphasis: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"]),
    generic: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby", "aria-roledescription"]),
    insertion: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"]),
    paragraph: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"]),
    presentation: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"]),
    strong: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"]),
    subscript: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"]),
    superscript: /* @__PURE__ */ new Set(["aria-label", "aria-labelledby"])
  };
  function hasGlobalAriaAttributes(element, role) {
    return [
      "aria-atomic",
      "aria-busy",
      "aria-controls",
      "aria-current",
      "aria-describedby",
      "aria-details",
      // "disabled",
      "aria-dropeffect",
      // "errormessage",
      "aria-flowto",
      "aria-grabbed",
      // "haspopup",
      "aria-hidden",
      // "invalid",
      "aria-keyshortcuts",
      "aria-label",
      "aria-labelledby",
      "aria-live",
      "aria-owns",
      "aria-relevant",
      "aria-roledescription"
    ].some(function(attributeName) {
      var _prohibitedAttributes;
      return element.hasAttribute(attributeName) && !((_prohibitedAttributes = prohibitedAttributes[role]) !== null && _prohibitedAttributes !== void 0 && _prohibitedAttributes.has(attributeName));
    });
  }
  function ignorePresentationalRole(element, implicitRole) {
    return hasGlobalAriaAttributes(element, implicitRole);
  }
  function getRole(element) {
    var explicitRole = getExplicitRole(element);
    if (explicitRole === null || explicitRole === "presentation") {
      var implicitRole = getImplicitRole(element);
      if (explicitRole !== "presentation" || ignorePresentationalRole(element, implicitRole || ""))
        return implicitRole;
    }
    return explicitRole;
  }
  function getImplicitRole(element) {
    var mappedByTag = localNameToRoleMappings[getLocalName(element)];
    if (mappedByTag !== void 0)
      return mappedByTag;
    switch (getLocalName(element)) {
      case "a":
      case "area":
      case "link":
        if (element.hasAttribute("href"))
          return "link";
        break;
      case "img":
        return element.getAttribute("alt") === "" && !ignorePresentationalRole(element, "img") ? "presentation" : "img";
      case "input": {
        var _ref = element, type = _ref.type;
        switch (type) {
          case "button":
          case "image":
          case "reset":
          case "submit":
            return "button";
          case "checkbox":
          case "radio":
            return type;
          case "range":
            return "slider";
          case "email":
          case "tel":
          case "text":
          case "url":
            return element.hasAttribute("list") ? "combobox" : "textbox";
          case "search":
            return element.hasAttribute("list") ? "combobox" : "searchbox";
          case "number":
            return "spinbutton";
          default:
            return null;
        }
      }
      case "select":
        return element.hasAttribute("multiple") || element.size > 1 ? "listbox" : "combobox";
    }
    return null;
  }
  function getExplicitRole(element) {
    var role = element.getAttribute("role");
    if (role !== null) {
      var explicitRole = role.trim().split(" ")[0];
      if (explicitRole.length > 0)
        return explicitRole;
    }
    return null;
  }

  // ../../node_modules/dom-accessibility-api/dist/util.mjs
  function isElement(node) {
    return node !== null && node.nodeType === node.ELEMENT_NODE;
  }
  function isHTMLTableCaptionElement(node) {
    return isElement(node) && getLocalName(node) === "caption";
  }
  function isHTMLInputElement(node) {
    return isElement(node) && getLocalName(node) === "input";
  }
  function isHTMLOptGroupElement(node) {
    return isElement(node) && getLocalName(node) === "optgroup";
  }
  function isHTMLSelectElement(node) {
    return isElement(node) && getLocalName(node) === "select";
  }
  function isHTMLTableElement(node) {
    return isElement(node) && getLocalName(node) === "table";
  }
  function isHTMLTextAreaElement(node) {
    return isElement(node) && getLocalName(node) === "textarea";
  }
  function safeWindow(node) {
    var _ref = node.ownerDocument === null ? node : node.ownerDocument, defaultView = _ref.defaultView;
    if (defaultView === null)
      throw new TypeError("no window available");
    return defaultView;
  }
  function isHTMLFieldSetElement(node) {
    return isElement(node) && getLocalName(node) === "fieldset";
  }
  function isHTMLLegendElement(node) {
    return isElement(node) && getLocalName(node) === "legend";
  }
  function isHTMLSlotElement(node) {
    return isElement(node) && getLocalName(node) === "slot";
  }
  function isSVGElement(node) {
    return isElement(node) && node.ownerSVGElement !== void 0;
  }
  function isSVGSVGElement(node) {
    return isElement(node) && getLocalName(node) === "svg";
  }
  function isSVGTitleElement(node) {
    return isSVGElement(node) && getLocalName(node) === "title";
  }
  function queryIdRefs(node, attributeName) {
    if (isElement(node) && node.hasAttribute(attributeName)) {
      var ids = node.getAttribute(attributeName).split(" "), root = node.getRootNode ? node.getRootNode() : node.ownerDocument;
      return ids.map(function(id) {
        return root.getElementById(id);
      }).filter(
        function(element) {
          return element !== null;
        }
        // TODO: why does this not narrow?
      );
    }
    return [];
  }
  function hasAnyConcreteRoles(node, roles) {
    return isElement(node) ? roles.indexOf(getRole(node)) !== -1 : !1;
  }

  // ../../node_modules/dom-accessibility-api/dist/accessible-name-and-description.mjs
  function asFlatString(s) {
    return s.trim().replace(/\s\s+/g, " ");
  }
  function isHidden(node, getComputedStyleImplementation) {
    if (!isElement(node))
      return !1;
    if (node.hasAttribute("hidden") || node.getAttribute("aria-hidden") === "true")
      return !0;
    var style = getComputedStyleImplementation(node);
    return style.getPropertyValue("display") === "none" || style.getPropertyValue("visibility") === "hidden";
  }
  function isControl(node) {
    return hasAnyConcreteRoles(node, ["button", "combobox", "listbox", "textbox"]) || hasAbstractRole(node, "range");
  }
  function hasAbstractRole(node, role) {
    if (!isElement(node))
      return !1;
    if (role === "range")
      return hasAnyConcreteRoles(node, ["meter", "progressbar", "scrollbar", "slider", "spinbutton"]);
    throw new TypeError("No knowledge about abstract role '".concat(role, "'. This is likely a bug :("));
  }
  function querySelectorAllSubtree(element, selectors) {
    var elements = arrayFrom(element.querySelectorAll(selectors));
    return queryIdRefs(element, "aria-owns").forEach(function(root) {
      elements.push.apply(elements, arrayFrom(root.querySelectorAll(selectors)));
    }), elements;
  }
  function querySelectedOptions(listbox) {
    return isHTMLSelectElement(listbox) ? listbox.selectedOptions || querySelectorAllSubtree(listbox, "[selected]") : querySelectorAllSubtree(listbox, '[aria-selected="true"]');
  }
  function isMarkedPresentational(node) {
    return hasAnyConcreteRoles(node, ["none", "presentation"]);
  }
  function isNativeHostLanguageTextAlternativeElement(node) {
    return isHTMLTableCaptionElement(node);
  }
  function allowsNameFromContent(node) {
    return hasAnyConcreteRoles(node, ["button", "cell", "checkbox", "columnheader", "gridcell", "heading", "label", "legend", "link", "menuitem", "menuitemcheckbox", "menuitemradio", "option", "radio", "row", "rowheader", "switch", "tab", "tooltip", "treeitem"]);
  }
  function isDescendantOfNativeHostLanguageTextAlternativeElement(node) {
    return !1;
  }
  function getValueOfTextbox(element) {
    return isHTMLInputElement(element) || isHTMLTextAreaElement(element) ? element.value : element.textContent || "";
  }
  function getTextualContent(declaration) {
    var content = declaration.getPropertyValue("content");
    return /^["'].*["']$/.test(content) ? content.slice(1, -1) : "";
  }
  function isLabelableElement(element) {
    var localName = getLocalName(element);
    return localName === "button" || localName === "input" && element.getAttribute("type") !== "hidden" || localName === "meter" || localName === "output" || localName === "progress" || localName === "select" || localName === "textarea";
  }
  function findLabelableElement(element) {
    if (isLabelableElement(element))
      return element;
    var labelableElement = null;
    return element.childNodes.forEach(function(childNode) {
      if (labelableElement === null && isElement(childNode)) {
        var descendantLabelableElement = findLabelableElement(childNode);
        descendantLabelableElement !== null && (labelableElement = descendantLabelableElement);
      }
    }), labelableElement;
  }
  function getControlOfLabel(label) {
    if (label.control !== void 0)
      return label.control;
    var htmlFor = label.getAttribute("for");
    return htmlFor !== null ? label.ownerDocument.getElementById(htmlFor) : findLabelableElement(label);
  }
  function getLabels(element) {
    var labelsProperty = element.labels;
    if (labelsProperty === null)
      return labelsProperty;
    if (labelsProperty !== void 0)
      return arrayFrom(labelsProperty);
    if (!isLabelableElement(element))
      return null;
    var document2 = element.ownerDocument;
    return arrayFrom(document2.querySelectorAll("label")).filter(function(label) {
      return getControlOfLabel(label) === element;
    });
  }
  function getSlotContents(slot) {
    var assignedNodes = slot.assignedNodes();
    return assignedNodes.length === 0 ? arrayFrom(slot.childNodes) : assignedNodes;
  }
  function computeTextAlternative(root) {
    var options = arguments.length > 1 && arguments[1] !== void 0 ? arguments[1] : {}, consultedNodes = new SetLike_default(), window2 = safeWindow(root), _options$compute = options.compute, compute = _options$compute === void 0 ? "name" : _options$compute, _options$computedStyl = options.computedStyleSupportsPseudoElements, computedStyleSupportsPseudoElements = _options$computedStyl === void 0 ? options.getComputedStyle !== void 0 : _options$computedStyl, _options$getComputedS = options.getComputedStyle, getComputedStyle2 = _options$getComputedS === void 0 ? window2.getComputedStyle.bind(window2) : _options$getComputedS, _options$hidden = options.hidden, hidden = _options$hidden === void 0 ? !1 : _options$hidden;
    function computeMiscTextAlternative(node, context) {
      var accumulatedText = "";
      if (isElement(node) && computedStyleSupportsPseudoElements) {
        var pseudoBefore = getComputedStyle2(node, "::before"), beforeContent = getTextualContent(pseudoBefore);
        accumulatedText = "".concat(beforeContent, " ").concat(accumulatedText);
      }
      var childNodes = isHTMLSlotElement(node) ? getSlotContents(node) : arrayFrom(node.childNodes).concat(queryIdRefs(node, "aria-owns"));
      if (childNodes.forEach(function(child) {
        var result = computeTextAlternative2(child, {
          isEmbeddedInLabel: context.isEmbeddedInLabel,
          isReferenced: !1,
          recursion: !0
        }), display = isElement(child) ? getComputedStyle2(child).getPropertyValue("display") : "inline", separator = display !== "inline" ? " " : "";
        accumulatedText += "".concat(separator).concat(result).concat(separator);
      }), isElement(node) && computedStyleSupportsPseudoElements) {
        var pseudoAfter = getComputedStyle2(node, "::after"), afterContent = getTextualContent(pseudoAfter);
        accumulatedText = "".concat(accumulatedText, " ").concat(afterContent);
      }
      return accumulatedText.trim();
    }
    function useAttribute(element, attributeName) {
      var attribute = element.getAttributeNode(attributeName);
      return attribute !== null && !consultedNodes.has(attribute) && attribute.value.trim() !== "" ? (consultedNodes.add(attribute), attribute.value) : null;
    }
    function computeTooltipAttributeValue(node) {
      return isElement(node) ? useAttribute(node, "title") : null;
    }
    function computeElementTextAlternative(node) {
      if (!isElement(node))
        return null;
      if (isHTMLFieldSetElement(node)) {
        consultedNodes.add(node);
        for (var children = arrayFrom(node.childNodes), i = 0; i < children.length; i += 1) {
          var child = children[i];
          if (isHTMLLegendElement(child))
            return computeTextAlternative2(child, {
              isEmbeddedInLabel: !1,
              isReferenced: !1,
              recursion: !1
            });
        }
      } else if (isHTMLTableElement(node)) {
        consultedNodes.add(node);
        for (var _children = arrayFrom(node.childNodes), _i = 0; _i < _children.length; _i += 1) {
          var _child = _children[_i];
          if (isHTMLTableCaptionElement(_child))
            return computeTextAlternative2(_child, {
              isEmbeddedInLabel: !1,
              isReferenced: !1,
              recursion: !1
            });
        }
      } else if (isSVGSVGElement(node)) {
        consultedNodes.add(node);
        for (var _children2 = arrayFrom(node.childNodes), _i2 = 0; _i2 < _children2.length; _i2 += 1) {
          var _child2 = _children2[_i2];
          if (isSVGTitleElement(_child2))
            return _child2.textContent;
        }
        return null;
      } else if (getLocalName(node) === "img" || getLocalName(node) === "area") {
        var nameFromAlt = useAttribute(node, "alt");
        if (nameFromAlt !== null)
          return nameFromAlt;
      } else if (isHTMLOptGroupElement(node)) {
        var nameFromLabel = useAttribute(node, "label");
        if (nameFromLabel !== null)
          return nameFromLabel;
      }
      if (isHTMLInputElement(node) && (node.type === "button" || node.type === "submit" || node.type === "reset")) {
        var nameFromValue = useAttribute(node, "value");
        if (nameFromValue !== null)
          return nameFromValue;
        if (node.type === "submit")
          return "Submit";
        if (node.type === "reset")
          return "Reset";
      }
      var labels = getLabels(node);
      if (labels !== null && labels.length !== 0)
        return consultedNodes.add(node), arrayFrom(labels).map(function(element) {
          return computeTextAlternative2(element, {
            isEmbeddedInLabel: !0,
            isReferenced: !1,
            recursion: !0
          });
        }).filter(function(label) {
          return label.length > 0;
        }).join(" ");
      if (isHTMLInputElement(node) && node.type === "image") {
        var _nameFromAlt = useAttribute(node, "alt");
        if (_nameFromAlt !== null)
          return _nameFromAlt;
        var nameFromTitle = useAttribute(node, "title");
        return nameFromTitle !== null ? nameFromTitle : "Submit Query";
      }
      if (hasAnyConcreteRoles(node, ["button"])) {
        var nameFromSubTree = computeMiscTextAlternative(node, {
          isEmbeddedInLabel: !1,
          isReferenced: !1
        });
        if (nameFromSubTree !== "")
          return nameFromSubTree;
      }
      return null;
    }
    function computeTextAlternative2(current, context) {
      if (consultedNodes.has(current))
        return "";
      if (!hidden && isHidden(current, getComputedStyle2) && !context.isReferenced)
        return consultedNodes.add(current), "";
      var labelAttributeNode = isElement(current) ? current.getAttributeNode("aria-labelledby") : null, labelElements = labelAttributeNode !== null && !consultedNodes.has(labelAttributeNode) ? queryIdRefs(current, "aria-labelledby") : [];
      if (compute === "name" && !context.isReferenced && labelElements.length > 0)
        return consultedNodes.add(labelAttributeNode), labelElements.map(function(element) {
          return computeTextAlternative2(element, {
            isEmbeddedInLabel: context.isEmbeddedInLabel,
            isReferenced: !0,
            // this isn't recursion as specified, otherwise we would skip
            // `aria-label` in
            // <input id="myself" aria-label="foo" aria-labelledby="myself"
            recursion: !1
          });
        }).join(" ");
      var skipToStep2E = context.recursion && isControl(current) && compute === "name";
      if (!skipToStep2E) {
        var ariaLabel = (isElement(current) && current.getAttribute("aria-label") || "").trim();
        if (ariaLabel !== "" && compute === "name")
          return consultedNodes.add(current), ariaLabel;
        if (!isMarkedPresentational(current)) {
          var elementTextAlternative = computeElementTextAlternative(current);
          if (elementTextAlternative !== null)
            return consultedNodes.add(current), elementTextAlternative;
        }
      }
      if (hasAnyConcreteRoles(current, ["menu"]))
        return consultedNodes.add(current), "";
      if (skipToStep2E || context.isEmbeddedInLabel || context.isReferenced) {
        if (hasAnyConcreteRoles(current, ["combobox", "listbox"])) {
          consultedNodes.add(current);
          var selectedOptions = querySelectedOptions(current);
          return selectedOptions.length === 0 ? isHTMLInputElement(current) ? current.value : "" : arrayFrom(selectedOptions).map(function(selectedOption) {
            return computeTextAlternative2(selectedOption, {
              isEmbeddedInLabel: context.isEmbeddedInLabel,
              isReferenced: !1,
              recursion: !0
            });
          }).join(" ");
        }
        if (hasAbstractRole(current, "range"))
          return consultedNodes.add(current), current.hasAttribute("aria-valuetext") ? current.getAttribute("aria-valuetext") : current.hasAttribute("aria-valuenow") ? current.getAttribute("aria-valuenow") : current.getAttribute("value") || "";
        if (hasAnyConcreteRoles(current, ["textbox"]))
          return consultedNodes.add(current), getValueOfTextbox(current);
      }
      if (allowsNameFromContent(current) || isElement(current) && context.isReferenced || isNativeHostLanguageTextAlternativeElement(current) || isDescendantOfNativeHostLanguageTextAlternativeElement(current)) {
        var accumulatedText2F = computeMiscTextAlternative(current, {
          isEmbeddedInLabel: context.isEmbeddedInLabel,
          isReferenced: !1
        });
        if (accumulatedText2F !== "")
          return consultedNodes.add(current), accumulatedText2F;
      }
      if (current.nodeType === current.TEXT_NODE)
        return consultedNodes.add(current), current.textContent || "";
      if (context.recursion)
        return consultedNodes.add(current), computeMiscTextAlternative(current, {
          isEmbeddedInLabel: context.isEmbeddedInLabel,
          isReferenced: !1
        });
      var tooltipAttributeValue = computeTooltipAttributeValue(current);
      return tooltipAttributeValue !== null ? (consultedNodes.add(current), tooltipAttributeValue) : (consultedNodes.add(current), "");
    }
    return asFlatString(computeTextAlternative2(root, {
      isEmbeddedInLabel: !1,
      // by spec computeAccessibleDescription starts with the referenced elements as roots
      isReferenced: compute === "description",
      recursion: !1
    }));
  }

  // ../../node_modules/dom-accessibility-api/dist/accessible-name.mjs
  function prohibitsNaming(node) {
    return hasAnyConcreteRoles(node, ["caption", "code", "deletion", "emphasis", "generic", "insertion", "paragraph", "presentation", "strong", "subscript", "superscript"]);
  }
  function computeAccessibleName(root) {
    var options = arguments.length > 1 && arguments[1] !== void 0 ? arguments[1] : {};
    return prohibitsNaming(root) ? "" : computeTextAlternative(root, options);
  }

  // page-script/page.ts
  var KEY = "__mistyAgentPageV1";
  Object.hasOwn(globalThis, KEY) || Object.defineProperty(globalThis, KEY, { value: {}, configurable: !0 });
  var P = globalThis[KEY];
  P.state ??= {
    documentId: "",
    refs: /* @__PURE__ */ new Map(),
    ids: /* @__PURE__ */ new WeakMap(),
    next: 1,
    mark: "",
    acted: !1
  };
  var S = P.state;

  // page-script/name.ts
  var styles = null, styleOf = (el, pseudo) => {
    let view = el.ownerDocument.defaultView;
    if (pseudo || !styles) return view.getComputedStyle(el, pseudo);
    let style = styles.get(el);
    return style || styles.set(el, style = view.getComputedStyle(el)), style;
  };
  P.accessibleName = (el) => computeAccessibleName(el, { getComputedStyle: styleOf });
  P.withStyles = (run) => {
    styles = /* @__PURE__ */ new WeakMap();
    try {
      return run();
    } finally {
      styles = null;
    }
  };

  // page-script/dom.ts
  var getter = (proto, name) => {
    let read = Object.getOwnPropertyDescriptor(proto, name).get;
    return (node) => read.call(node);
  }, parentOf = getter(Node.prototype, "parentElement"), activeOf = getter(Document.prototype, "activeElement"), fieldsOf = getter(HTMLFormElement.prototype, "elements"), attr = (el, name) => Element.prototype.getAttribute.call(el, name), one = (el, selector) => Element.prototype.querySelector.call(el, selector), every = (selector) => [
    ...Document.prototype.querySelectorAll.call(document, selector)
  ], fits = (el, selector) => Element.prototype.matches.call(el, selector), hitAt = (doc, x, y) => {
    let hit = Document.prototype.elementFromPoint.call(doc, x, y);
    for (let depth = 0; hit?.shadowRoot && depth < 16; depth++) {
      let inner = hit.shadowRoot.elementFromPoint(x, y);
      if (!inner || inner === hit) break;
      hit = inner;
    }
    return hit;
  }, up = (el) => parentOf(el) ?? el.getRootNode().host ?? null, around = (el, selector) => {
    for (let node = el; node; node = up(node)) if (fits(node, selector)) return node;
    return null;
  };

  // page-script/core.ts
  var clip = (value, limit) => {
    let text = String(value ?? "").replace(/\s+/g, " ").trim();
    return text.length > limit ? text.slice(0, limit - 1) + "\u2026" : text;
  };
  P.clip = clip;
  var implicitInputRole = (el) => {
    let type = (el.getAttribute("type") || "text").toLowerCase();
    return ["button", "submit", "reset", "image"].includes(type) ? "button" : type === "checkbox" ? el.getAttribute("role") === "switch" ? "switch" : "checkbox" : type === "radio" ? "radio" : type === "range" ? "slider" : type === "number" ? "spinbutton" : type === "search" ? el.hasAttribute("list") ? "combobox" : "searchbox" : type === "hidden" ? "" : type === "file" ? "button" : ["email", "tel", "text", "url", "password", ""].includes(type) && el.hasAttribute("list") ? "combobox" : "textbox";
  }, named = (el) => el.hasAttribute("aria-label") || el.hasAttribute("aria-labelledby"), ofPage = (el) => !el.closest(
    "article,aside,main,nav,section,[role=article],[role=complementary],[role=main],[role=navigation],[role=region]"
  );
  P.role = (el) => {
    let explicit = (el.getAttribute("role") || "").trim().split(/\s+/)[0].toLowerCase();
    if (explicit && explicit !== "none" && explicit !== "presentation") return explicit;
    if (explicit === "none" || explicit === "presentation") return "";
    switch (el.tagName.toLowerCase()) {
      case "a":
      case "area":
        return el.hasAttribute("href") ? "link" : "";
      case "button":
        return "button";
      case "input":
        return implicitInputRole(el);
      case "textarea":
        return "textbox";
      case "select":
        return el.multiple || Number(el.getAttribute("size")) > 1 ? "listbox" : "combobox";
      case "option":
        return "option";
      case "img":
        return el.getAttribute("alt") === "" ? "" : "img";
      case "h1":
      case "h2":
      case "h3":
      case "h4":
      case "h5":
      case "h6":
        return "heading";
      case "ul":
      case "ol":
      case "menu":
        return "list";
      case "li":
        return "listitem";
      case "nav":
        return "navigation";
      case "main":
        return "main";
      case "aside":
        return "complementary";
      case "header":
        return ofPage(el) ? "banner" : "";
      case "footer":
        return ofPage(el) ? "contentinfo" : "";
      case "search":
        return "search";
      case "output":
        return "status";
      case "form":
        return named(el) ? "form" : "";
      case "table":
        return "table";
      case "tr":
        return "row";
      case "td":
        return el.closest("table")?.matches("[role=grid],[role=treegrid]") ? "gridcell" : "cell";
      case "th":
        return el.getAttribute("scope") === "row" ? "rowheader" : "columnheader";
      case "dialog":
        return "dialog";
      case "fieldset":
        return "group";
      case "summary":
        return "button";
      case "progress":
        return "progressbar";
      case "meter":
        return "meter";
      case "iframe":
      case "frame":
        return "iframe";
      case "article":
        return "article";
      case "section":
        return named(el) ? "region" : "";
      case "label":
        return "";
      default:
        return el.isContentEditable && el.getAttribute("contenteditable") !== null ? "textbox" : "";
    }
  };
  P.interactiveRoles = /* @__PURE__ */ new Set([
    "link",
    "button",
    "checkbox",
    "radio",
    "switch",
    "textbox",
    "searchbox",
    "combobox",
    "listbox",
    "option",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "slider",
    "spinbutton",
    "treeitem",
    "gridcell",
    "columnheader"
  ]);
  var nameFromContent = /* @__PURE__ */ new Set([
    "button",
    "link",
    "checkbox",
    "radio",
    "switch",
    "option",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "heading",
    "cell",
    "gridcell",
    "columnheader",
    "rowheader",
    "treeitem",
    "tooltip",
    "row",
    "clickable"
  ]), OWN_CONTROLS = "button,input:not([type=hidden]),select,textarea,[role=button],[role=checkbox],[role=switch],[role=menuitem],[role=tab],[role=combobox]", textOf = (node, budget = 400) => {
    let value = node.innerText ?? node.textContent ?? "";
    return clip(value, budget);
  }, labelFor = (el) => {
    let doc = el.ownerDocument, parts = [];
    if (el.id)
      for (let label of doc.querySelectorAll("label[for]"))
        label.htmlFor === el.id && parts.push(textOf(label, 200));
    let wrapping = el.closest("label");
    if (wrapping) {
      let copy = wrapping.cloneNode(!0);
      for (let control of copy.querySelectorAll("input,select,textarea")) control.remove();
      parts.push(clip(copy.textContent, 200));
    }
    return parts.filter(Boolean).join(" ");
  };
  P.name = (el, role = P.role(el)) => {
    if (!((role === "link" || role === "clickable") && el.querySelector(OWN_CONTROLS)))
      try {
        let name = P.accessibleName(el);
        if (name && name.trim()) return clip(name, 160);
      } catch {
      }
    return ownName(el, role);
  };
  var ownName = (el, role) => {
    let doc = el.ownerDocument, labelledby = (el.getAttribute("aria-labelledby") || "").split(/\s+/).filter(Boolean).map((id) => doc.getElementById(id)).filter(Boolean).map((node) => textOf(node, 200)).join(" ");
    if (labelledby.trim()) return clip(labelledby, 160);
    let aria = el.getAttribute("aria-label");
    if (aria && aria.trim()) return clip(aria, 160);
    let tag = el.tagName.toLowerCase();
    if (tag === "input" || tag === "select" || tag === "textarea") {
      let type = (el.getAttribute("type") || "").toLowerCase();
      if (["button", "submit", "reset"].includes(type))
        return clip(
          el.value || (type === "submit" ? "Submit" : type === "reset" ? "Reset" : ""),
          160
        );
      if (type === "image") return clip(el.getAttribute("alt") || "Submit", 160);
      if (type === "file")
        return clip(labelFor(el) || `Choose file (${el.getAttribute("accept") || "any file"})`, 160);
      let label = labelFor(el);
      return clip(label || el.getAttribute("title") || el.getAttribute("placeholder") || el.getAttribute("name") || "", 160);
    }
    if (tag === "img" || tag === "area")
      return clip(el.getAttribute("alt") || el.getAttribute("title") || "", 160);
    if (tag === "iframe" || tag === "frame")
      return clip(el.getAttribute("title") || el.getAttribute("name") || "", 160);
    if (tag === "fieldset") return clip(el.querySelector(":scope > legend")?.textContent || "", 160);
    if (tag === "table") return clip(el.querySelector(":scope > caption")?.textContent || "", 160);
    if (nameFromContent.has(role) || tag === "summary") {
      let inner = (role === "link" || role === "clickable") && el.querySelector(OWN_CONTROLS), text = textOf(el, 160);
      if (inner) {
        let copy = el.cloneNode(!0);
        for (let control of copy.querySelectorAll(OWN_CONTROLS)) control.remove();
        text = clip(copy.textContent, 160) || text;
      }
      if (text) return text;
      let image = el.querySelector("img[alt],svg[aria-label],[role=img][aria-label]");
      if (image) return clip(image.getAttribute("alt") || image.getAttribute("aria-label"), 160);
    }
    return clip(el.getAttribute("title") || "", 160);
  };
  P.hiddenSelf = (el) => {
    if (el.hidden || el.inert || el.getAttribute("aria-hidden") === "true") return !0;
    let tag = el.tagName;
    if (tag === "SCRIPT" || tag === "STYLE" || tag === "NOSCRIPT" || tag === "TEMPLATE" || tag === "HEAD" || tag === "META" || tag === "LINK" || tag === "INPUT" && (el.getAttribute("type") || "").toLowerCase() === "hidden") return !0;
    let style = el.ownerDocument.defaultView.getComputedStyle(el);
    if (style.display === "none") return !0;
    if (Number.parseInt(style.zIndex, 10) < 0 && style.position !== "static") {
      let box = el.getBoundingClientRect(), x = box.left + box.width / 2, y = box.top + box.height / 2, view = el.ownerDocument.defaultView;
      if (box.width > 0 && box.height > 0 && x >= 0 && y >= 0 && x < view.innerWidth && y < view.innerHeight) {
        let top = hitAt(el.ownerDocument, x, y);
        if (top && top !== el && !el.contains(top)) return !0;
      }
    }
    return !1;
  };
  P.invisible = (el) => {
    let style = el.ownerDocument.defaultView.getComputedStyle(el);
    return style.visibility === "hidden" || style.visibility === "collapse";
  };
  P.hidden = (el) => {
    for (let node = el; node && node.nodeType === 1; node = up(node) ?? node.ownerDocument?.defaultView?.frameElement)
      if (P.hiddenSelf(node)) return !0;
    return P.invisible(el);
  };
  P.secret = (el) => {
    let tag = el.tagName;
    if (tag !== "INPUT" && tag !== "TEXTAREA") return "";
    let type = (el.getAttribute("type") || "").toLowerCase(), auto = (el.getAttribute("autocomplete") || "").toLowerCase();
    return type === "password" || /current-password|new-password/.test(auto) ? "password" : /one-time-code/.test(auto) ? "one-time code" : /cc-number|cc-csc|cc-exp/.test(auto) || /^(card|cc)[-_ ]?(number|num|cvc|cvv|csc)$/i.test(el.getAttribute("name") || "") ? "payment card" : "";
  };
  P.fingerprint = (el) => JSON.stringify([
    el.tagName,
    P.role(el),
    P.name(el).slice(0, 80),
    el.getAttribute("type") || "",
    el.getAttribute("href") || ""
  ]);
  P.frameChain = (el) => {
    let chain = [];
    for (let view = el.ownerDocument.defaultView; view && view !== view.parent; view = view.parent) {
      let frame;
      try {
        frame = view.frameElement;
      } catch {
        frame = null;
      }
      if (!frame) break;
      chain.unshift([frame, frame.contentDocument]);
    }
    return chain;
  };
  P.register = (el) => {
    let id = S.ids.get(el);
    return id || (id = `e${S.next++}`, S.ids.set(el, id)), S.refs.set(id, { el, frames: P.frameChain(el), fp: P.fingerprint(el) }), id;
  };
  var stale = (error) => ({ ok: !1, error });
  P.resolve = (ref, documentId = S.documentId) => {
    if (!S.documentId || documentId !== S.documentId)
      return stale("The page changed since its snapshot. Take a new snapshot.");
    let record = S.refs.get(ref);
    if (!record) return stale(`Ref ${ref} is not in the latest snapshot. Take a new snapshot.`);
    let { el, frames, fp } = record;
    return !(el.isConnected && frames.every(([frame, doc]) => frame.isConnected && frame.contentDocument === doc)) || P.fingerprint(el) !== fp ? (S.refs.delete(ref), stale(`The control ${ref} changed or is gone. Take a new snapshot.`)) : { ok: !0, el };
  };
  P.describe = (el) => {
    if (!el || el.nodeType !== 1) return "";
    let role = P.role(el) || el.tagName.toLowerCase(), name = P.name(el);
    return name ? `${role} "${clip(name, 60)}"` : role;
  };

  // page-script/tree.ts
  var MAX_SCAN = 25e3, quote = (text) => `"${String(text).replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`, STRUCTURE = /* @__PURE__ */ new Set([
    "navigation",
    "main",
    "complementary",
    "form",
    "dialog",
    "alertdialog",
    "alert",
    "region",
    "article",
    "banner",
    "contentinfo",
    "search",
    "group",
    "radiogroup",
    "toolbar",
    "menu",
    "menubar",
    "tablist",
    "tabpanel",
    "tree",
    "grid",
    "treegrid",
    "table",
    "row",
    "cell",
    "rowheader",
    "list",
    "listitem",
    "heading",
    "img",
    "status",
    "progressbar",
    "meter",
    "iframe"
  ]), LEAF = /* @__PURE__ */ new Set([
    "button",
    "link",
    "checkbox",
    "radio",
    "switch",
    "textbox",
    "searchbox",
    "spinbutton",
    "slider",
    "option",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "heading",
    "img",
    "clickable",
    "columnheader"
  ]), INTERACTIVE_CURSORS = /* @__PURE__ */ new Set([
    "pointer",
    "move",
    "grab",
    "grabbing",
    "cell",
    "zoom-in",
    "zoom-out",
    "col-resize",
    "row-resize",
    "ew-resize",
    "ns-resize",
    "all-scroll",
    "crosshair",
    "context-menu"
  ]), DISTINCT_TAGS = /* @__PURE__ */ new Set(["BUTTON", "INPUT", "SELECT", "TEXTAREA", "SUMMARY"]), DISTINCT_ROLES = /* @__PURE__ */ new Set([
    "button",
    "checkbox",
    "radio",
    "switch",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "combobox",
    "textbox",
    "searchbox",
    "spinbutton",
    "slider"
  ]), OWN_STATE = ["aria-haspopup", "aria-expanded", "aria-checked", "aria-pressed"], cursorCache = /* @__PURE__ */ new WeakMap(), cursorOf = (el) => (cursorCache.has(el) || cursorCache.set(el, el.ownerDocument.defaultView.getComputedStyle(el).cursor), cursorCache.get(el)), states = (el, role, node) => {
    let aria = (name) => el.getAttribute(name), props = node.props;
    if (role === "heading" && props.push(`level=${Number(aria("aria-level") || el.tagName.slice(1)) || 2}`), ["checkbox", "radio", "switch", "menuitemcheckbox", "menuitemradio"].includes(role)) {
      let checked = el.tagName === "INPUT" ? el.indeterminate ? "mixed" : String(el.checked) : aria("aria-checked");
      props.push(checked === "true" ? "checked" : checked === "mixed" ? "mixed" : "unchecked");
    }
    let pressed = aria("aria-pressed");
    pressed === "true" && props.push("pressed"), pressed === "mixed" && props.push("pressed=mixed");
    let expanded = el.tagName === "SUMMARY" && el.parentElement?.tagName === "DETAILS" ? el.parentElement.open : ["true", "false"].includes(aria("aria-expanded")) ? aria("aria-expanded") === "true" : void 0;
    if (expanded !== void 0 && props.push(expanded ? "expanded" : "collapsed"), (aria("aria-selected") === "true" || el.tagName === "OPTION" && el.selected) && props.push("selected"), aria("aria-current") && aria("aria-current") !== "false" && props.push("current"), (el.matches(":disabled") || el.closest("[aria-disabled]")?.getAttribute("aria-disabled") === "true") && props.push("disabled"), (el.required || aria("aria-required") === "true") && props.push("required"), (aria("aria-invalid") === "true" || el.validity && el.willValidate && !el.validity.valid && el.value) && props.push("invalid"), (el.readOnly || aria("aria-readonly") === "true") && props.push("readonly"), role === "textbox" && (el.tagName === "TEXTAREA" || aria("aria-multiline") === "true" || el.isContentEditable) && props.push("multiline"), el.tagName === "INPUT") {
      let type = (el.getAttribute("type") || "").toLowerCase();
      [
        "date",
        "time",
        "datetime-local",
        "month",
        "week",
        "number",
        "email",
        "tel",
        "url",
        "color"
      ].includes(type) && props.push(`type=${type}`);
    }
    let hint = el.getAttribute("placeholder");
    hint && hint.trim() && hint.trim() !== node.name && props.push(`hint=${quote(P.clip(hint.trim(), 60))}`);
    let format = el.getAttribute("data-date-format") || el.tagName === "INPUT" && el.getAttribute("pattern");
    format && props.push(`format=${quote(P.clip(format, 40))}`);
    let popup = aria("aria-haspopup");
    /^(true|menu|listbox|tree|grid|dialog)$/.test(popup || "") && role !== "combobox" && props.push(`popup=${popup === "true" ? "menu" : popup}`), role === "link" && el.closest("a[target=_blank], area[target=_blank]") && props.push("new tab");
    let state = el.getAttribute("data-state");
    state && /^(open|closed|on|off|checked|unchecked|active|inactive)$/.test(state) && !aria("aria-expanded") && !aria("aria-checked") && !aria("aria-pressed") && !aria("aria-selected") && props.push(`state=${state}`);
  }, valueOf = (el, role) => {
    if (el.tagName === "SELECT")
      return Array.from(el.selectedOptions).map((option) => option.text.trim()).join(", ");
    if (el.tagName === "INPUT" || el.tagName === "TEXTAREA") {
      let type = (el.getAttribute("type") || "").toLowerCase();
      return ["checkbox", "radio", "button", "submit", "reset", "image", "file"].includes(type) ? type === "file" && el.files?.length ? Array.from(el.files).map((file) => file.name).join(", ") : void 0 : P.clip(el.value, 300);
    }
    if (role === "textbox" && el.isContentEditable)
      return P.clip(el.innerText ?? el.textContent, 300);
    if (["slider", "spinbutton", "progressbar", "meter"].includes(role))
      return el.getAttribute("aria-valuetext") || el.getAttribute("aria-valuenow") || el.value;
    if (role === "combobox")
      return P.clip(el.getAttribute("aria-valuetext") || el.value || "", 200) || void 0;
  }, linkUrl = (el) => {
    let href = el.getAttribute("href");
    if (!href || href.startsWith("javascript:")) return "";
    try {
      let url = new URL(href, el.baseURI);
      return P.clip(
        url.origin === location.origin ? url.pathname + url.search + url.hash : url.href,
        120
      ).replace(/[[\]]/g, encodeURIComponent);
    } catch {
      return "";
    }
  }, scrollRoom = (el, style) => {
    let signal = style.scrollbarWidth && style.scrollbarWidth !== "auto" || style.scrollbarGutter && style.scrollbarGutter !== "auto", y = /(auto|scroll|overlay)/.test(style.overflowY) || signal, x = /(auto|scroll|overlay)/.test(style.overflowX) || signal, height = el.scrollHeight - el.clientHeight, width = el.scrollWidth - el.clientWidth, roomY = y && height >= 4, roomX = x && width >= 4;
    if (!roomY && !roomX) return null;
    let parts = [], px = (value) => `${Math.round(value)}px`;
    if (roomY) {
      let below = height - el.scrollTop;
      below >= 4 && parts.push(`${px(below)} below`), el.scrollTop >= 4 && parts.push(`${px(el.scrollTop)} above`);
    }
    if (roomX) {
      let right = width - el.scrollLeft;
      right >= 4 && parts.push(`${px(right)} right`), el.scrollLeft >= 4 && parts.push(`${px(el.scrollLeft)} left`);
    }
    return { text: parts.join(", ") };
  }, distinct = (el) => {
    if (DISTINCT_TAGS.has(el.tagName)) return !(el.tagName === "INPUT" && el.type === "hidden");
    let role = el.getAttribute("role");
    if (role && DISTINCT_ROLES.has(role) || el.isContentEditable && el.getAttribute("contenteditable") !== null || OWN_STATE.some((name) => el.hasAttribute(name) && el.getAttribute(name) !== "false"))
      return !0;
    let style = el.ownerDocument.defaultView.getComputedStyle(el);
    return !style.display.startsWith("inline") && scrollRoom(el, style) !== null;
  }, DROP_ROLES = /* @__PURE__ */ new Set([
    "region",
    "group",
    "listitem",
    "row",
    "cell",
    "article",
    "tabpanel",
    "form",
    "dialog",
    "figure",
    "list",
    "complementary"
  ]);
  P.build = (root, limits = {}) => P.withStyles(() => buildTree(root, limits));
  var buildTree = (root, limits = {}) => {
    let maxRefs = limits.maxRefs ?? 800, tree = { role: "root", children: [], props: [] }, scanned = 0, refs = 0, scanLimited = !1, interactive = [], pushText = (parent, raw) => {
      let text = raw.replace(/\s+/g, " ").trim();
      if (!text) return;
      let last = parent.children[parent.children.length - 1];
      last && last.text !== void 0 && !last.closed ? last.text = `${last.text} ${text}` : parent.children.push({ text });
    }, close = (parent) => {
      let last = parent.children[parent.children.length - 1];
      last && last.text !== void 0 && (last.closed = !0);
    }, visitChildren = (el, parent, textHidden) => {
      let kids = el.shadowRoot ? el.shadowRoot.childNodes : el.tagName === "SLOT" ? el.assignedNodes({ flatten: !0 }) : el.childNodes;
      for (let child of kids) {
        if (scanLimited) return;
        child.nodeType === 3 ? textHidden || pushText(parent, child.data) : child.nodeType === 1 && visit(child, parent);
      }
    }, visitDistinct = (el, parent) => {
      let kids = el.shadowRoot ? el.shadowRoot.childNodes : el.tagName === "SLOT" ? el.assignedNodes({ flatten: !0 }) : el.childNodes;
      for (let child of kids) {
        if (scanLimited) return;
        if (child.nodeType === 1) {
          if (++scanned > MAX_SCAN) {
            scanLimited = !0;
            return;
          }
          P.hiddenSelf(child) || (distinct(child) ? visit(child, parent) : visitDistinct(child, parent));
        }
      }
    }, visit = (el, parent) => {
      if (++scanned > MAX_SCAN) {
        scanLimited = !0;
        return;
      }
      if (P.hiddenSelf(el)) return;
      let style = el.ownerDocument.defaultView.getComputedStyle(el), invisible = style.visibility === "hidden" || style.visibility === "collapse", block = !style.display.startsWith("inline") && style.display !== "contents";
      block && close(parent);
      let role = P.role(el);
      if (role === "iframe") {
        let node2 = { role: "iframe", name: P.name(el, role), children: [], props: [] }, doc = null;
        try {
          doc = el.contentDocument;
        } catch {
          doc = null;
        }
        if (doc?.body && (doc.body.isContentEditable || doc.designMode === "on"))
          visit(doc.body, node2);
        else if (doc?.body) visitChildren(doc.body, node2, !1);
        else {
          let origin = "", src = el.getAttribute("src") || "";
          try {
            origin = src && !src.startsWith("about:") ? new URL(src, el.baseURI).origin : "";
          } catch {
            origin = "";
          }
          node2.props.push(origin ? `cross-origin ${origin}` : "cross-origin");
        }
        parent.children.push(node2), close(parent);
        return;
      }
      let secret = P.secret(el), clickable = !1;
      if (!role && !invisible && el !== el.ownerDocument.body) {
        let parentEl = el.parentElement, tabbable = el.hasAttribute("tabindex") && el.tabIndex >= 0, cursor = cursorOf(el), pointer = INTERACTIVE_CURSORS.has(cursor) && (!parentEl || cursorOf(parentEl) !== cursor), toggle = el.hasAttribute("aria-haspopup") && el.getAttribute("aria-haspopup") !== "false" || el.getAttribute("data-toggle") === "dropdown";
        clickable = tabbable || toggle || pointer || el.hasAttribute("onclick") || el.hasAttribute("onmousedown") || el.hasAttribute("onmouseup"), clickable && (role = "clickable");
      }
      let draggable = !invisible && el.getAttribute("draggable") === "true";
      draggable && !role && (role = "clickable");
      let scroll = block && el !== el.ownerDocument.body && el !== el.ownerDocument.documentElement ? scrollRoom(el, style) : null, scrollable = !!scroll, named3 = DROP_ROLES.has(role) && !invisible && P.name(el, role) !== "", acts = !invisible && (P.interactiveRoles.has(role) || clickable || draggable || named3);
      if (!acts && !scrollable && !STRUCTURE.has(role)) {
        visitChildren(el, parent, invisible), block && close(parent);
        return;
      }
      let node = {
        role: role || "generic",
        name: role ? P.name(el, role) : "",
        children: [],
        props: []
      };
      if ((acts || scrollable) && (secret ? node.props.push(`${secret} \u2014 only the person may enter it`) : refs < maxRefs && (node.ref = P.register(el), refs++)), scroll && node.props.push(scroll.text ? `scrollable: ${scroll.text}` : "scrollable"), draggable && node.props.push("draggable"), role && states(el, role, node), !secret) {
        let value = valueOf(el, role);
        value !== void 0 && value !== "" && (node.value = value);
      }
      if (role === "link" && (node.url = linkUrl(el)), el.tagName === "SELECT") {
        let count2 = 0;
        for (let option of el.options) {
          if (count2++ >= 40) {
            node.children.push({ text: `\u2026 ${el.options.length - 40} more options` });
            break;
          }
          node.children.push({
            role: "option",
            name: P.clip(option.text, 100),
            children: [],
            props: option.selected ? ["selected"] : option.disabled ? ["disabled"] : []
          });
        }
      } else LEAF.has(node.role) && (node.name || node.ref) ? invisible || visitDistinct(el, node) : visitChildren(el, node, invisible);
      node.ref && interactive.push(node), (!(!node.name && !node.ref && !node.children.length && !node.value) || node.role === "img") && parent.children.push(node), block && close(parent);
    };
    return root.nodeType === 9 ? visitChildren(root.body || root.documentElement, tree, !1) : visit(root, tree), { tree, interactive, scanLimited, refLimited: refs >= maxRefs };
  };
  P.line = (node) => {
    let line = `- ${node.role}`;
    node.name && (line += ` ${quote(node.name)}`);
    for (let prop of node.props) line += ` [${prop}]`;
    return node.ref && (line += ` [ref=${node.ref}]`), node.url && (line += ` [url=${node.url}]`), node.value !== void 0 && (line += `: ${quote(P.clip(node.value, 300))}`), line;
  };
  var CHROME = /* @__PURE__ */ new Set(["navigation", "banner", "contentinfo", "complementary", "menubar"]), CHROME_CHARS = 1500, count = (node) => 1 + (node.children || []).reduce((sum, child) => sum + count(child), 0), render = (tree, maxChars, chromeCap) => {
    let lines = [], chars = 0, truncated = !1, emit = (depth, line, box) => {
      if (truncated || box?.full) return !1;
      let text = "  ".repeat(depth) + line;
      return box && box.used + text.length + 1 > box.cap ? (box.full = !0, !1) : chars + text.length + 1 > maxChars ? (truncated = !0, !1) : (lines.push(text), chars += text.length + 1, box && (box.used += text.length + 1), !0);
    }, walk = (node, depth, box) => {
      for (let child of node.children) {
        if (truncated) return;
        if (box?.full) {
          box.skipped += count(child);
          continue;
        }
        if (child.text !== void 0) {
          !emit(depth, `- text: ${P.clip(child.text, 600)}`, box) && box && box.skipped++;
          continue;
        }
        if (child.children.length === 1 && child.children[0].text !== void 0 && !child.ref && !child.name && child.value === void 0) {
          !emit(depth, `${P.line(child)}: ${P.clip(child.children[0].text, 600)}`, box) && box && box.skipped++;
          continue;
        }
        if (!emit(depth, child.children.length ? `${P.line(child)}:` : P.line(child), box)) {
          box && (box.skipped += count(child));
          continue;
        }
        if (!box && chromeCap < 1 / 0 && CHROME.has(child.role)) {
          let menu = { cap: chromeCap, used: 0, skipped: 0, full: !1 };
          walk(child, depth + 1, menu), menu.skipped && emit(
            depth + 1,
            `- text: (${menu.skipped} more items in this ${child.role} left out so the page's content fits; browser_find searches them)`
          );
        } else walk(child, depth + 1, box);
      }
    };
    return walk(tree, 0, void 0), { text: lines.join(`
`), truncated };
  };
  P.serialize = (tree, maxChars) => {
    let whole = render(tree, maxChars, 1 / 0);
    return whole.truncated ? render(tree, maxChars, Math.min(CHROME_CHARS, Math.floor(maxChars / 8))) : whole;
  };
  P.sweep = () => {
    for (let [ref, record] of S.refs) record.el.isConnected || S.refs.delete(ref);
  };
  var ERROR_PAGE = /\b404\b|page not found|not found|can.?t (find|locate) (that|this|the) page|page (doesn.?t|does not|no longer) exist|no longer available/i, notes = () => {
    let out = [], said = `${document.title || ""} ${document.querySelector("h1")?.innerText ?? ""}`;
    (document.body?.innerText ?? "").length < 6e3 && ERROR_PAGE.test(said) && out.push(
      `This is an error page (${quote(P.clip(said, 80))}): the address is wrong or gone. Find the page through the site's own search or links, or a web search, instead of guessing another address.`
    );
    let popup = P.coveringPopup();
    return popup && !popup.empty && out.push(
      `A popup covers this page (${quote(popup.name)}). Close it first: ${popup.close ? `click ${P.register(popup.close)}` : "it has no close button, so click what lets you past it, or ask the person"}.`
    ), out.map((note) => `- note: ${note}
`).join("");
  };
  P.snapshot = (args) => {
    if (args.refBase && (innerWidth < 80 || innerHeight < 40))
      return { ok: !1, error: "The frame is too small to read." };
    S.documentId || (S.documentId = args.candidateId), args.refBase && S.next < args.refBase && (S.next = args.refBase), P.sweep();
    let built = P.build(document, { maxRefs: args.maxRefs }), out = P.serialize(built.tree, args.maxChars ?? 24e3);
    return {
      ok: !0,
      documentId: S.documentId,
      url: location.href,
      tree: notes() + (out.text || "- text: (the page shows no readable content)"),
      truncated: out.truncated || built.scanLimited || built.refLimited
    };
  };
  P.find = (args) => {
    S.documentId || (S.documentId = args.candidateId), P.sweep();
    let built = P.build(document, { maxRefs: 2e3 }), words2 = String(args.query || "").toLowerCase().split(/[^\p{L}\p{N}]+/u).filter((word2) => word2.length > 1), phrase = String(args.query || "").toLowerCase().trim(), roleWords = {
      __proto__: null,
      button: ["button", "clickable"],
      link: ["link"],
      field: ["textbox", "searchbox", "combobox", "spinbutton"],
      box: ["textbox", "searchbox", "checkbox", "combobox"],
      input: ["textbox", "searchbox", "combobox", "spinbutton"],
      checkbox: ["checkbox", "switch"],
      tab: ["tab"],
      menu: ["menuitem", "menu"],
      dropdown: ["combobox", "listbox"],
      option: ["option"],
      toggle: ["switch", "checkbox", "button", "clickable", "radio"],
      switch: ["switch", "checkbox", "clickable"]
    }, content = words2.filter((word2) => !roleWords[word2]), scored = built.interactive.map((node) => {
      let haystack = `${node.role} ${node.name} ${node.value ?? ""} ${node.url ?? ""}`.toLowerCase(), score = 0, named3 = 0;
      for (let word2 of words2)
        haystack.includes(word2) && (score += 2), haystack.includes(word2) && !roleWords[word2] && named3++, roleWords[word2]?.includes(node.role) && (score += 3);
      return phrase && node.name.toLowerCase() === phrase ? score += 8 : phrase.length > 3 && haystack.includes(phrase) && (score += 4), { node, score, named: named3 };
    }).filter((item) => item.score > 0).sort((a, b) => b.score - a.score).slice(0, Math.min(20, args.limit ?? 8)), strong = scored.some((item) => content.length === 0 || item.named * 2 >= content.length);
    return { ok: !0, matches: scored.map((item) => P.line(item.node)), weak: !strong };
  };
  P.markdown = (args) => {
    let built = P.build(document, { maxRefs: 0 }), out = [], chars = 0, max = args.maxChars ?? 12e4, truncated = !1, push = (text) => {
      if (!(truncated || !text)) {
        if (chars + text.length > max) {
          truncated = !0;
          return;
        }
        out.push(text), chars += text.length + 1;
      }
    }, inline = (node) => node.text !== void 0 ? node.text : node.role === "link" && node.url ? `[${node.name || node.url}](${node.url})` : node.name || node.children.map(inline).join(" "), walk = (node, indent) => {
      for (let child of node.children) {
        if (child.text !== void 0) {
          push(indent + child.text);
          continue;
        }
        switch (child.role) {
          case "heading":
            push(
              `
${"#".repeat(Math.min(6, Number((child.props.find((p) => p.startsWith("level=")) || "level=2").slice(6)) || 2))} ${child.name}`
            );
            break;
          case "link":
            push(`${indent}[${child.name || child.url}](${child.url})`);
            break;
          case "img":
            child.name && push(`${indent}![${child.name}]`);
            break;
          case "listitem":
            push(`${indent}- ${child.children.map(inline).join(" ").trim()}`);
            break;
          case "row":
            push(
              `| ${child.children.map((cell) => inline(cell).replace(/\|/g, "\\|")).join(" | ")} |`
            );
            break;
          case "textbox":
          case "searchbox":
          case "combobox":
          case "button":
          case "clickable":
          case "option":
            break;
          default:
            walk(child, child.role === "list" ? indent + "  " : indent);
        }
      }
    };
    return walk(built.tree, ""), {
      ok: !0,
      markdown: out.join(`
`).replace(/\n{3,}/g, `

`).trim(),
      truncated
    };
  };
  P.part = ({ selector, documentId, maxChars }) => {
    let found = P.pick({ selector, documentId });
    if (!found.ok) return found;
    let text = found.el.innerText ?? found.el.textContent ?? "", links = [...found.el.querySelectorAll("a[href]")].slice(0, 100).map((link) => ({ text: (link.innerText ?? "").trim().slice(0, 120), url: link.href }));
    return { ok: !0, text: text.slice(0, maxChars), truncated: text.length > maxChars, links };
  };

  // page-script/consequence.ts
  var KINDS = ["payment", "delete", "publish", "send"], words = (list) => new RegExp(`(^|[^\\p{L}\\p{N}])(?:${list})($|[^\\p{L}\\p{N}])`, "iu"), inside = (list) => new RegExp(list, "u"), kindWords = [
    [
      "payment",
      [
        words(
          "pay|pay now|buy|buy now|purchase|place (?:your )?order|order now|submit order|complete (?:your )?(?:order|purchase|payment)|confirm (?:and pay|payment|purchase|order)|checkout|check out|donate|transfer|withdraw|send money|subscribe|start (?:my )?(?:subscription|membership|trial)|pagar|comprar|finalizar (?:compra|pedido)|realizar pedido|confirmar (?:compra|pedido|pago)|payer|acheter|commander|passer (?:la )?commande|valider (?:la )?commande|bezahlen|kaufen|jetzt kaufen|zur kasse|bestellen|kostenpflichtig bestellen|paga|acquista|ordina|betalen|kopen|bestellen|afrekenen|\u043E\u043F\u043B\u0430\u0442\u0438\u0442\u044C|\u043A\u0443\u043F\u0438\u0442\u044C|\u0437\u0430\u043A\u0430\u0437\u0430\u0442\u044C|\u043E\u0444\u043E\u0440\u043C\u0438\u0442\u044C \u0437\u0430\u043A\u0430\u0437"
        ),
        inside("\u8CFC\u5165|\u652F\u6255|\u6CE8\u6587|\u51B3\u6E08|\u6C7A\u6E08|\u8D2D\u4E70|\u8CFC\u8CB7|\u652F\u4ED8|\u4ED8\u6B3E|\u4E0B\u5355|\u4E0B\u55AE|\u7ED3\u8D26|\u7D50\u5E33|\uAD6C\uB9E4|\uACB0\uC81C|\uC8FC\uBB38")
      ]
    ],
    [
      "delete",
      [
        words(
          "delete|remove|erase|destroy|discard|trash|permanently|deactivate|unsubscribe|cancel (?:my )?(?:subscription|membership|account|order)|close (?:my )?account|eliminar|borrar|supprimer|effacer|l\xF6schen|entfernen|excluir|apagar|elimina|cancella|verwijderen|\u0443\u0434\u0430\u043B\u0438\u0442\u044C"
        ),
        inside("\u524A\u9664|\u5220\u9664|\u522A\u9664|\uC0AD\uC81C")
      ]
    ],
    [
      "publish",
      [
        words(
          "publish|make public|go live|post|tweet|share publicly|share|grant access|give access|publicar|publier|ver\xF6ffentlichen|posten|pubblica|publiceren|plaatsen|\u043E\u043F\u0443\u0431\u043B\u0438\u043A\u043E\u0432\u0430\u0442\u044C"
        ),
        inside("\u516C\u958B|\u6295\u7A3F|\u53D1\u5E03|\u767C\u5E03|\u53D1\u8868|\u767C\u8868|\uAC8C\uC2DC")
      ]
    ],
    [
      "send",
      [
        words(
          "send|submit|turn in|hand in|invite|reply|reply all|forward|comment|message|enviar|responder|comentar|envoyer|r\xE9pondre|commenter|senden|absenden|antworten|kommentieren|invia|rispondi|commenta|verzenden|versturen|\u043E\u0442\u043F\u0440\u0430\u0432\u0438\u0442\u044C|\u043E\u0442\u0432\u0435\u0442\u0438\u0442\u044C"
        ),
        inside("\u9001\u4FE1|\u8FD4\u4FE1|\u53D1\u9001|\u767C\u9001|\u50B3\u9001|\u56DE\u590D|\u56DE\u8986|\uBCF4\uB0B4\uAE30|\uC804\uC1A1|\uB2F5\uC7A5")
      ]
    ]
  ], kindOfText = (text) => kindWords.find(([, patterns]) => patterns.some((pattern) => pattern.test(text || "")))?.[0] ?? "", iconWords = [
    ["payment", /\b(pay|buy|purchase|checkout)\b/],
    ["delete", /\b(delete|remove|trash|bin|erase|destroy)\b/],
    ["publish", /\b(publish|tweet|share)\b/],
    ["send", /\b(send|submit|reply|paper ?plane)\b/]
  ], kindOfIcon = (el) => {
    let said = [el, ...[...el.querySelectorAll("svg,use,i,span,img")].slice(0, 10)].flatMap(
      (part) => ["id", "class", "name", "data-testid", "data-icon", "href", "src"].map(
        (name) => attr(part, name) ?? ""
      )
    ).join(" ").replace(/([a-z])([A-Z])/g, "$1 $2").replace(/[^A-Za-z]+/g, " ").toLowerCase();
    return iconWords.find(([, pattern]) => pattern.test(said))?.[0] ?? "";
  }, BUTTON = "button,summary,[role=button],[role=menuitem],[role=menuitemcheckbox],[role=menuitemradio],input[type=submit],input[type=button],input[type=image],input[type=reset]", TOGGLE = "input[type=checkbox],input[type=radio],[role=checkbox],[role=radio],[role=switch]", FIELD = "input,select,textarea,[role=textbox],[role=searchbox],[role=combobox],[role=listbox],[role=slider],[contenteditable]:not([contenteditable=false])", CONTROL = `a[href],area[href],label,[role=link],[role=tab],[role=option],[role=treeitem],[onclick],${BUTTON},${TOGGLE},${FIELD}`, SUBMIT = "button:not([type]),button[type=submit],input[type=submit],input[type=image]", formOf = (el) => el.form ?? around(el, "form"), submitOf = (form) => [...fieldsOf(form)].find((field) => fits(field, SUBMIT)) ?? one(form, "input[type=image]"), wordsOf = (el) => {
    let control = fits(el, CONTROL), shown = P.clip(el.innerText ?? el.textContent ?? "", 400), words2 = [
      P.name(el, P.role(el) || "clickable"),
      // Something with no role is named by its own words only when they are few. A box full of text isn't a button.
      control || shown.length <= 80 ? shown : "",
      el.tagName === "INPUT" && fits(el, BUTTON) ? el.value : "",
      attr(el, "title") ?? ""
    ];
    return !control && shown.length > 80 && (words2[0] = ""), [...new Set(words2.map((word2) => P.clip(word2, 200)).filter(Boolean))];
  }, paymentAddress = /(^|[/._-])(checkout|payments?|pay|billing|purchase|orders?)([/._-]|$)/i, paymentFields = '[autocomplete*="cc-"],input[name*="card" i][name*="number" i],input[name*="cardnumber" i],input[id*="cardnumber" i],input[name*="cvv" i],input[name*="cvc" i]', paymentFrames = 'iframe[src*="stripe" i],iframe[src*="braintree" i],iframe[src*="adyen" i],iframe[src*="paypal" i],iframe[src*="checkout" i],iframe[src*="payment" i],iframe[title*="payment" i],iframe[title*="card" i],iframe[name*="card" i]', addressOf = (form, el = null) => {
    let action = el && attr(el, "formaction") || attr(form, "action") || "";
    try {
      return action && new URL(action, document.baseURI).href;
    } catch {
      return action;
    }
  };
  P.formAddress = addressOf;
  var paysWith = (form, el = null) => {
    if (one(form, paymentFields) || one(form, paymentFrames)) return !0;
    let address = addressOf(form, el);
    return !!address && paymentAddress.test(address.replace(/^[a-z]+:\/\/[^/]*/i, "").split(/[?#]/)[0]);
  }, searchWords = words("search|find|filter|buscar|rechercher|suchen|cerca|zoeken|\u043F\u043E\u0438\u0441\u043A"), searchWordsInside = inside("\u691C\u7D22|\u641C\u7D22|\u641C\u5C0B|\uAC80\uC0C9"), labelOf = (el) => [
    attr(el, "aria-label"),
    attr(el, "placeholder"),
    attr(el, "name"),
    attr(el, "data-placeholder"),
    P.name(el)
  ].filter(Boolean).join(" "), searches = (el) => {
    if (["searchbox", "combobox"].includes(attr(el, "role")) || attr(el, "type") === "search" || around(el, "[role=search],search"))
      return !0;
    let label = labelOf(el);
    return searchWords.test(label) || searchWordsInside.test(label);
  }, onlySearches = (form) => {
    let written = [...fieldsOf(form)].filter((field) => P.editable(field));
    return written.length === 1 && searches(written[0]);
  }, paysNow = /^(pay( now)?|place (your )?order|submit order|complete (your )?(order|purchase|payment)|confirm (and pay|payment|purchase|order)|send money|transfer|withdraw)[\s\d.,$€£¥!]*$/i, opensPage = (el) => fits(el, "a[href]") && attr(el, "role") !== "button" && !formOf(el) && /^https?:/.test(el.href) && !attr(el, "href").startsWith("#"), AGREES = /^(ok|okay|yes|confirm|continue|proceed|i('m| am) sure|i understand|sí|si|oui|ja|да|はい|确定|確定|是|예|확인)(?![\p{L}])/iu, DIALOG = "dialog,[role=dialog],[role=alertdialog],[aria-modal=true]", questionOf = (el) => {
    let dialog = around(el, DIALOG);
    if (!dialog) return "";
    let text = P.clip(dialog.innerText ?? dialog.textContent ?? "", 2e3);
    return [one(dialog, "h1,h2,h3,[role=heading]")?.textContent ?? "", P.name(dialog, "dialog"), ...text.match(/[^.!?。？]*[?？]/g) ?? []].join(" . ");
  }, providersFrame = () => window !== window.top && /stripe|braintree|adyen|paypal|klarna|checkout|payment/i.test(location.host + location.pathname), isFieldOnly = (el) => fits(el, FIELD) && !fits(el, BUTTON) && !fits(el, TOGGLE), kindOfClick = (el) => {
    if (isFieldOnly(el) || el.tagName === "LABEL" && el.control) return "";
    let opens = opensPage(el), said = wordsOf(el).filter((word2) => !opens || word2.length <= 80), form = formOf(el), submits = !!form && fits(el, SUBMIT);
    if (submits && paysWith(form, el) || providersFrame()) return "payment";
    let kinds = new Set(said.map(kindOfText));
    said.length || kinds.add(kindOfIcon(el)), said.some((word2) => AGREES.test(word2)) && kinds.add(kindOfText(questionOf(el)));
    let kind = KINDS.find((one2) => kinds.has(one2)) ?? "";
    return fits(el, TOGGLE) ? kind === "payment" || kind === "send" ? "" : kind : kind === "payment" && opens && !said.some((word2) => paysNow.test(word2)) || kind === "send" && submits && onlySearches(form) ? "" : kind;
  }, controlAt = (place) => {
    let control = around(place, CONTROL);
    if (control) return control;
    let pointer = (el) => el && el.ownerDocument.defaultView.getComputedStyle(el).cursor === "pointer", found = place;
    for (; pointer(found) && pointer(up(found)); ) found = up(found);
    return found;
  };
  P.reached = (el, hit = el) => {
    let found = /* @__PURE__ */ new Set([el]);
    for (let place of [el, hit]) {
      let control = controlAt(place);
      found.add(control);
      let field = around(control, "label")?.control;
      field && found.add(field);
    }
    return [...found];
  };
  var question = (el) => {
    let [name, ...others] = wordsOf(el), shows2 = others.filter((word2) => !name.includes(word2) && !word2.includes(name));
    return P.describe(el) + (shows2.length ? ` (it shows \u201C${P.clip(shows2.join("\u201D and \u201C"), 120)}\u201D)` : "");
  }, totalOf = (kind, reached) => kind === "payment" ? P.total(reached.flatMap((el) => wordsOf(el))) : null, sealOf = (kind, reached) => JSON.stringify([
    kind,
    totalOf(kind, reached),
    reached.map((el) => {
      let form = formOf(el);
      return [P.fingerprint(el), wordsOf(el), form ? addressOf(form, el) : "", kindOfIcon(el)];
    })
  ]);
  P.judgeClick = (el, hit) => {
    let reached = P.reached(el, hit), kinds = reached.map(kindOfClick), kind = KINDS.find((one2) => kinds.includes(one2)) ?? "", named3 = reached.find((each) => wordsOf(each).length);
    return {
      kind,
      unclear: !kind && !named3 && !reached.some(isFieldOnly),
      control: question(kind ? reached[kinds.indexOf(kind)] : named3 ?? el),
      total: totalOf(kind, reached),
      seal: sealOf(kind, reached)
    };
  };
  var composerWords = words(
    "message|reply|comment|write|compose|chat|tweet|post|mensaje|responder|comentario|\xE9crire|message|r\xE9pondre|commentaire|nachricht|antworten|kommentar|messaggio|rispondi|commento|bericht|\u0441\u043E\u043E\u0431\u0449\u0435\u043D\u0438\u0435|\u043E\u0442\u0432\u0435\u0442\u0438\u0442\u044C"
  ), composerWordsInside = inside(
    "\u30E1\u30C3\u30BB\u30FC\u30B8|\u8FD4\u4FE1|\u30B3\u30E1\u30F3\u30C8|\u6D88\u606F|\u8A0A\u606F|\u56DE\u590D|\u56DE\u8986|\u8BC4\u8BBA|\u7559\u8A00|\uBA54\uC2DC\uC9C0|\uB2F5\uAE00|\uB313\uAE00"
  ), besideSendButton = (el) => {
    let box = up(el);
    for (let depth = 0; box && depth < 5; depth++, box = up(box)) {
      let buttons = [
        ...Element.prototype.querySelectorAll.call(box, "button,[role=button],input[type=submit]")
      ];
      if (buttons.length > 40) return !1;
      if (buttons.some((button) => ["send", "publish"].includes(kindOfClick(button)))) return !0;
    }
    return !1;
  }, composerSends = (el) => {
    if (searches(el)) return !1;
    let multiline = el.isContentEditable || el.tagName === "TEXTAREA" || attr(el, "role") === "textbox";
    if (!multiline && !P.editable(el)) return !1;
    let label = labelOf(el);
    return besideSendButton(el) || multiline && (composerWords.test(label) || composerWordsInside.test(label));
  };
  P.judgeKey = (el, key) => {
    let judged2 = (kind, control, reached, unclear = !1) => ({
      kind,
      unclear,
      control,
      total: totalOf(kind, reached),
      seal: sealOf(kind, reached)
    });
    if (key === "Enter" || key === "Space") {
      if (fits(el, `a[href],[role=link],${BUTTON},${TOGGLE}`)) return P.judgeClick(el, el);
      if (key === "Space") return judged2("", P.describe(el), [el]);
      let form = formOf(el), submit = form && submitOf(form), pressed = submit ? kindOfClick(submit) : providersFrame() || form && paysWith(form) ? "payment" : "", sends = el.tagName === "TEXTAREA" && pressed !== "payment" ? "" : pressed, kind = sends || (composerSends(el) ? "send" : ""), control = submit && sends ? `Enter, which presses ${question(submit)}` : `Enter in ${P.describe(el) || "the page"}`, unclear = !kind && submit && !wordsOf(submit).length && !searches(el);
      return judged2(kind, control, submit ? [el, submit] : [el], !!unclear);
    }
    let deletes = (key === "Delete" || key === "Backspace") && !P.editable(el);
    return judged2(deletes ? "delete" : "", `${key} in ${P.describe(el) || "the page"}`, [el]);
  };

  // page-script/total.ts
  var CURRENCIES = {
    "\u20AC": "EUR",
    "\xA3": "GBP",
    "\xA5": "JPY",
    "\u20B9": "INR",
    $: "USD"
  }, SIGN = "(?:US|CA|AU?|NZ|HK|S|R|MX)?\\$|\u20AC|\xA3|\xA5|\u20B9|\\b(?:USD|EUR|GBP|JPY|INR|CAD|AUD|NZD|CHF|SEK|NOK|DKK|PLN|MXN|BRL|SGD|HKD)\\b", NUMBER = "\\d{1,3}(?:[.,'\\u00a0\\u202f ]\\d{3})+(?:[.,]\\d{1,2})?|\\d+(?:[.,]\\d{1,2})?", amountBefore = new RegExp(`(${SIGN})\\s?(${NUMBER})(?![\\d.,]*\\d)`, "g"), amountAfter = new RegExp(`(${NUMBER})\\s?(${SIGN})`, "g"), TOTAL = /(?<!sub[- ]?)total|amount due|due (today|now)|order amount|you(’|'| wi)ll pay|to pay|gesamt|summe|importe|montant|totale|totaal|итого|к оплате|合計|总计|總計|합계/i, REPEATS = /renew|recurring|subscription|free trial|(per|every|each|a|\/) ?(day|week|month|mo|quarter|year|yr)\b|monthly|yearly|annual|weekly|instal?lments?/i, centsOf = (written) => {
    let decimal = /[.,](\d{1,2})$/.exec(written), whole = (decimal ? written.slice(0, decimal.index) : written).replace(/\D/g, "");
    return Number(whole) * 100 + (decimal ? Number(decimal[1].padEnd(2, "0")) : 0);
  }, currencyOf = (sign) => CURRENCIES[sign] ?? sign.toUpperCase(), amountsIn = (text) => {
    let before = [...text.matchAll(amountBefore)];
    return (before.length ? before.map(([, sign, number]) => [sign, number]) : [...text.matchAll(amountAfter)].map(([, number, sign]) => [sign, number])).map(([sign, number]) => ({
      cents: centsOf(number),
      currency: currencyOf(sign)
    }));
  };
  P.total = (said) => {
    if (window !== window.top) return null;
    let shown = document.body?.innerText ?? document.body?.textContent ?? "", lines = shown.slice(0, 2e5).split(`
`).map((line) => line.trim()).filter(Boolean), amounts = said.flatMap(amountsIn);
    return lines.forEach((line, at) => {
      if (!TOTAL.test(line)) return;
      let beside = amountsIn(line);
      amounts.push(...beside.length ? beside : amountsIn(lines.slice(at + 1, at + 3).join(`
`)));
    }), !amounts.length || amounts.some(({ currency }) => currency !== amounts[0].currency) ? null : {
      cents: Math.max(...amounts.map(({ cents }) => cents)),
      currency: amounts[0].currency,
      repeats: REPEATS.test(shown) || said.some((word2) => REPEATS.test(word2))
    };
  };

  // page-script/act.ts
  var fail = (error) => ({ ok: !1, error }), contains = (el, node) => {
    for (let current = node; current; current = current.parentNode || current.host)
      if (current === el) return !0;
    return !1;
  }, receives = (el, hit) => !!hit && (contains(el, hit) || contains(hit, el) || hit.closest("label")?.control === el), shows = (el) => {
    let box = el.getBoundingClientRect();
    return box.width > 0 && box.height > 0;
  }, textField = (el) => el.tagName === "TEXTAREA" || el.tagName === "INPUT" && ["text", "search", "email", "url", "tel", "number", "password", ""].includes(
    (attr(el, "type") || "text").toLowerCase()
  );
  P.editable = (el) => !!el && (el.isContentEditable || textField(el) && !el.readOnly && !el.disabled);
  P.pick = ({ selector, documentId }) => {
    let ref = /^(?:ref=)?(e\d{1,8})$/.exec(String(selector ?? "").trim());
    if (ref) return P.resolve(ref[1], documentId);
    let found;
    try {
      found = every(selector);
    } catch {
      return { ...fail("That isn't a CSS selector or a ref from a snapshot."), notASelector: !0 };
    }
    let el = found.find(shows) ?? found[0];
    return el ? { ok: !0, el } : fail("Nothing on the page matches that selector.");
  };
  var named2 = (label) => {
    let wanted = label.trim().toLowerCase(), controls = P.build(document, { maxRefs: 2e3 }).interactive.map((node) => ({
      name: node.name.toLowerCase(),
      el: S.refs.get(node.ref).el
    })), exact = controls.filter((one2) => one2.name === wanted), found = exact.length ? exact : controls.filter((one2) => wanted && one2.name.includes(wanted));
    return found.length === 1 ? { ok: !0, el: found[0].el } : fail(
      found.length ? `${found.length} controls on the page are called that. Name the one you mean with a ref from browser_snapshot.` : `Nothing on the page is called \u201C${P.clip(label, 80)}\u201D.`
    );
  }, target = (args) => {
    let selector = String(args.selector ?? "").trim(), label = String(args.label ?? "").trim();
    if (!selector) return named2(label);
    let picked = P.pick(args), isRef = /^(?:ref=)?e\d+$/.test(selector);
    return picked.ok || isRef ? picked : label ? named2(label) : picked.notASelector ? named2(selector) : picked;
  }, usable = (el) => {
    if (P.hidden(el)) return fail(`${P.describe(el)} is hidden.`);
    for (let node = el; node; node = up(node))
      if (fits(node, ":disabled,[aria-disabled=true]"))
        return fail(`${P.describe(el)} is turned off on the page.`);
    return null;
  }, FRAME = "iframe,frame,object,embed", IN_A_FRAME = "That is a frame with a page of its own. Use a control inside it, by its ref from browser_snapshot.", places = (box) => {
    let inset = (size) => Math.min(Math.max(2, size / 4), 8), [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
    return [
      [x, y],
      [box.left + inset(box.width), y],
      [box.right - inset(box.width), y],
      [x, box.top + inset(box.height)],
      [x, box.bottom - inset(box.height)]
    ];
  }, outward = (frame, x, y) => {
    let edge = frame.getBoundingClientRect(), style = frame.ownerDocument.defaultView.getComputedStyle(frame), at = {
      x: edge.left + frame.clientLeft + (parseFloat(style.paddingLeft) || 0) + x,
      y: edge.top + frame.clientTop + (parseFloat(style.paddingTop) || 0) + y
    }, over = hitAt(frame.ownerDocument, at.x, at.y);
    return over === frame ? { ok: !0, ...at } : { ok: !1, over };
  }, onWindow = (el, x, y) => {
    let at = { ok: !0, x, y };
    for (let [frame] of P.frameChain(el).reverse())
      if (at = outward(frame, at.x, at.y), !at.ok) return at;
    return at;
  };
  P.framePoint = (frame, x, y) => {
    let top = frame.getBoundingClientRect().top + y;
    (top < 0 || top > innerHeight) && frame.ownerDocument.defaultView.scrollBy({ top: top - innerHeight / 2, behavior: "instant" });
    let at = outward(frame, x, y);
    return at.ok ? onWindow(frame, at.x, at.y) : { ok: !1 };
  };
  var reach = (el) => {
    let view = el.ownerDocument.defaultView;
    ((box2) => box2.top < 0 || box2.left < 0 || box2.bottom > view.innerHeight || box2.right > view.innerWidth)(el.getBoundingClientRect()) && el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    let box = el.getBoundingClientRect();
    if (box.width < 1 || box.height < 1) return fail(`${P.describe(el)} isn't visible on the page.`);
    let over = null;
    for (let [x, y] of places(box)) {
      if (x < 0 || y < 0 || x >= view.innerWidth || y >= view.innerHeight) continue;
      let hit = hitAt(el.ownerDocument, x, y);
      if (!receives(el, hit)) {
        over ??= hit;
        continue;
      }
      if (fits(hit, FRAME)) return fail(IN_A_FRAME);
      let at = onWindow(el, x, y);
      if (at.ok) return { ok: !0, hit, x: at.x, y: at.y };
      over ??= at.over;
    }
    return fail(
      `${P.describe(el)} is covered by ${over && P.describe(over) || "something else"}. Close or scroll past it first.`
    );
  }, word = (value) => typeof value == "string" && value.trim() ? value.trim().slice(0, 300) : null, byId = (el, name) => (attr(el, name) ?? "").split(/\s+/).filter(Boolean).map((id) => el.ownerDocument.getElementById(id)?.textContent ?? "").join(" "), forLock = (el, action) => {
    let written = action !== "click" && P.editable(el), inner = [...el.shadowRoot?.children ?? []].map((part) => /^(style|link|script)$/i.test(part.tagName) ? "" : part.innerText ?? "").join(" "), pictures = [...el.querySelectorAll("img[alt],svg title")].slice(0, 5).map((image) => image.getAttribute("alt") ?? image.textContent).join(" "), button = el.tagName === "INPUT" && /^(button|submit|reset|image)$/i.test(el.type), form = el.form ?? el.closest("form"), link = el.closest("a[href],area[href]");
    return {
      action,
      tag: el.tagName.toLowerCase(),
      inputType: word(attr(el, "type")),
      role: word(attr(el, "role")),
      text: written ? "" : [
        el.innerText ?? el.textContent ?? "",
        inner,
        button ? el.value : "",
        pictures,
        attr(el, "alt") ?? ""
      ].join(" ").replace(/\s+/g, " ").trim().slice(0, 2e3),
      ariaLabel: word(`${attr(el, "aria-label") ?? ""} ${byId(el, "aria-labelledby")}`),
      title: word(attr(el, "title")),
      name: word(attr(el, "name")),
      id: word(attr(el, "id")),
      placeholder: word(attr(el, "placeholder")),
      autocomplete: word(attr(el, "autocomplete")),
      href: link ? String(link.href?.baseVal ?? link.href) : null,
      formAction: form ? P.formAddress(form, el) || location.href : null,
      insideForm: !!form,
      isFormSubmit: !!form && (el.type === "submit" || el.type === "image"),
      hasElementIdentity: !0
    };
  }, lockTargets = (reached, action) => {
    let found = new Set(reached);
    for (let el of reached)
      for (let root = el.getRootNode(); root instanceof ShadowRoot; root = root.host.getRootNode())
        found.add(root.host);
    return [...found].map((el) => forLock(el, action));
  };
  P.prepareClick = (args) => {
    S.acted = !0;
    let found = target(args);
    if (!found.ok) return found;
    let el = found.el, stopped = usable(el);
    if (stopped) return stopped;
    if (fits(el, FRAME)) return fail(IN_A_FRAME);
    if (fits(el, "select"))
      return fail("Choose from this list with browser_type, with the option as its text.");
    let point = reach(el);
    return point.ok ? judged(el, point) : point;
  };
  var judged = (el, point) => {
    let reached = P.reached(el, point.hit);
    return reached.some((each) => fits(each, "input[type=file]")) ? fail("Choose a file on a website with browser_upload.") : {
      ok: !0,
      x: point.x,
      y: point.y,
      name: P.describe(el),
      ...P.judgeClick(el, point.hit),
      targets: lockTargets(reached, "click")
    };
  }, fieldIn = (el) => P.editable(el) || el.tagName === "SELECT" || el.tagName === "INPUT" ? el : el.querySelector(
    'input:not([type=hidden]),textarea,[contenteditable=""],[contenteditable=true]'
  ) ?? el, typed = (args) => {
    if (args.selector || args.label) {
      let found = target(args);
      return found.ok ? { ok: !0, el: fieldIn(found.el) } : found;
    }
    let el = activeOf(document) ?? document.body;
    return fits(el, FRAME) ? fail(IN_A_FRAME) : { ok: !0, el };
  };
  P.prepareType = (args) => {
    S.acted = !0;
    let found = typed(args);
    if (!found.ok) return found;
    let el = found.el, secret = P.secret(el);
    if (secret) return fail(`This is a ${secret} field. The person fills it in themselves.`);
    if (el !== document.body) {
      let stopped = usable(el);
      if (stopped) return stopped;
    }
    let label = el.labels?.[0]?.textContent ?? "", called = ["name", "id", "placeholder", "aria-label", "title", "autocomplete"].map(
      (name) => attr(el, name) ?? ""
    ), targets = lockTargets([el], args.key ? "keyPress" : "typeText");
    return args.key === "Enter" && el.tagName !== "TEXTAREA" && targets[0].insideForm && (targets[0].isFormSubmit = !0), {
      ok: !0,
      name: P.describe(el) || "the page",
      called: [...called, label, P.name(el)].filter(Boolean),
      ...P.judgeKey(el, args.key ?? ""),
      targets
    };
  };
  P.write = (args) => {
    let now = P.prepareType(args);
    if (!now.ok) return now;
    if (now.seal !== args.seal) return fail("The page changed before the typing. Look at it again.");
    let el = typed(args).el;
    if (typeof args.text == "string") return fill(el, args.text);
    el !== document.body && !contains(el, activeOf(document)) && el.focus();
    let active = activeOf(el.ownerDocument);
    return el === document.body || contains(el, active) ? { ok: !0 } : fail(`${P.describe(el)} didn't take the focus.`);
  };
  var choose = (el, text) => {
    let view = el.ownerDocument.defaultView, options = [...el.options], open = options.filter((option2) => !option2.disabled), option = open.find((one2) => one2.value === text || one2.text.trim() === text) ?? open.find((one2) => one2.text.trim().toLowerCase() === text.trim().toLowerCase());
    return option ? (el.focus(), el.value = option.value, option.selected = !0, el.dispatchEvent(new view.Event("input", { bubbles: !0 })), el.dispatchEvent(new view.Event("change", { bubbles: !0 })), { ok: !0, value: option.text.trim() }) : fail(
      `The list has no such option. It has: ${options.slice(0, 20).map((one2) => one2.text.trim()).join(", ")}.`
    );
  }, fill = (el, text) => {
    let view = el.ownerDocument.defaultView, doc = el.ownerDocument;
    if (el.tagName === "SELECT") return choose(el, text);
    let isText = textField(el);
    if (el.tagName === "INPUT" && !isText && /^(checkbox|radio|button|submit|reset|image|file|hidden)$/i.test(el.type))
      return fail(`${P.describe(el)} isn't a field to write in. Click it instead.`);
    if (el.readOnly || el.disabled) return fail(`${P.describe(el)} can't be changed.`);
    if (el.tagName === "INPUT" || isText) {
      if (el.focus(), isText && (el.select(), doc.execCommand(text ? "insertText" : "delete", !1, text)), el.value !== text) {
        let kind = el.tagName === "INPUT" ? view.HTMLInputElement : view.HTMLTextAreaElement;
        Object.getOwnPropertyDescriptor(kind.prototype, "value").set.call(el, text), el.dispatchEvent(
          new view.InputEvent("input", { bubbles: !0, inputType: "insertText", data: text })
        ), el.dispatchEvent(new view.Event("change", { bubbles: !0 }));
      }
      return { ok: !0, value: P.clip(el.value, 200) };
    }
    if (!el.isContentEditable) return fail(`${P.describe(el) || "That"} isn't a field to write in.`);
    el.focus();
    let selection = view.getSelection(), all = doc.createRange();
    return all.selectNodeContents(el), selection.removeAllRanges(), selection.addRange(all), doc.execCommand(text ? "insertText" : "delete", !1, text) ? { ok: !0, value: P.clip(el.innerText ?? el.textContent ?? "", 200) } : fail("The website didn't take the text.");
  };

  // page-script/read.ts
  P.mark = ({ token }) => (S.mark = token, { ok: !0 });
  var CHALLENGE = /performing security verification|checking your browser|checking if the site connection is secure|verify(ing)? you are (a )?human|press (&|and) hold/;
  P.waitCheck = ({ selector }) => {
    let text = (document.body?.innerText ?? document.body?.textContent ?? "").toLowerCase(), box = selector ? P.pick({ selector }) : null;
    if (box?.notASelector) return box;
    let size = box?.el?.getBoundingClientRect();
    return {
      ok: !0,
      url: location.href,
      mark: S.mark,
      ready: document.readyState !== "loading",
      complete: document.readyState === "complete",
      challenge: /^just a moment/i.test(document.title || "") || text.length < 3e3 && CHALLENGE.test(text),
      shows: !!size && size.width > 0 && size.height > 0
    };
  };
  P.scroll = async ({ deltaY }) => {
    let page = document.scrollingElement ?? document.documentElement, target2 = page;
    if (page.scrollHeight <= innerHeight + 4) {
      let boxes = every("*").slice(0, 5e3).filter(
        (el) => el.scrollHeight > el.clientHeight + 4 && /auto|scroll|overlay/.test(getComputedStyle(el).overflowY)
      ), size = (el) => el.clientWidth * el.clientHeight;
      target2 = boxes.reduce(
        (most, el) => most === page || size(el) > size(most) ? el : most,
        target2
      );
    }
    let before = target2.scrollTop;
    target2.scrollBy({ top: deltaY, behavior: "instant" }), await pause(300);
    let tall = target2 === page ? innerHeight : target2.clientHeight;
    return {
      ok: !0,
      scrolled: Math.round(target2.scrollTop - before),
      atStart: target2.scrollTop <= 1,
      atEnd: target2.scrollTop + tall >= target2.scrollHeight - 2
    };
  };
  var own = (node) => node?.nodeType === 1 && (node.hasAttribute("data-misty-agent-cursor") || node.id === "misty-agent-ring"), pageReacted = (records, styled) => {
    let now = performance.now(), real = !1;
    for (let record of records)
      if (!(own(record.target) || [...record.addedNodes].some(own) || [...record.removedNodes].some(own))) {
        if (record.type === "attributes") {
          if (record.oldValue === record.target.getAttributeNS(record.attributeNamespace, record.attributeName))
            continue;
          if (record.attributeName === "style") {
            let last = styled.get(record.target) ?? -1e9;
            if (styled.set(record.target, now), now - last <= 200) continue;
          }
        }
        real = !0;
      }
    return real;
  };
  P.settle = ({ quietMs = 200, maxMs = 1500 }) => new Promise((resolve) => {
    let styled = /* @__PURE__ */ new WeakMap(), started = Date.now(), last = started, observer = new MutationObserver((records) => {
      pageReacted(records, styled) && (last = Date.now());
    });
    observer.observe(document, {
      subtree: !0,
      childList: !0,
      attributes: !0,
      attributeOldValue: !0,
      characterData: !0
    });
    let timer = setInterval(() => {
      !(document.readyState !== "loading" && Date.now() - last >= quietMs) && Date.now() - started < maxMs || (clearInterval(timer), observer.disconnect(), resolve({ ok: !0 }));
    }, 50);
  });
  var DECLINE = /^(reject|decline|deny|refuse)( all)?( cookies)?$|^(use |allow )?(only )?(strictly )?(necessary|essential|required)( cookies)?( only)?$|^only (necessary|essential|required)( cookies)?$|^reject (all )?(non-essential|optional|additional)( cookies)?$|^continue without (accepting|agreeing)$|^(don't|do not) accept$/i, CLOSE = /^(close|dismiss|no,? thanks|not now|maybe later|skip|×|✕|x)( (banner|notice|dialog|cookie (banner|notice)))?$/i, ACCEPT = /accept|agree|allow|got it|^ok$|understand/i, NOT_CLOSE = /sign ?up|subscribe|join|register|log ?in|sign ?in|accept|agree|allow|claim|get |yes|continue(?! without)|submit|buy|shop/i, CONTROLS = 'button,[role=button],a[href="#"],a:not([href]),input[type=button],input[type=submit]', labelOf2 = (el) => P.clip(
    (el.innerText ?? el.textContent) || el.value || el.getAttribute("aria-label") || el.getAttribute("title") || "",
    60
  ).replace(/[.!]+$/, "").trim(), callsItself = (el) => `${attr(el, "id") ?? ""} ${attr(el, "class") ?? ""} ${attr(el, "aria-label") ?? ""}`, hide = (box) => box.style.setProperty("display", "none", "important"), hideEmptyCovers = () => {
    for (let tries = 0, cover = P.coveringPopup(); cover?.empty && tries < 3; tries++, cover = P.coveringPopup())
      hide(cover.box);
  }, shownControls = () => {
    let roots = [document], found = [];
    for (let index = 0; index < roots.length && index < 50; index++) {
      let all = index ? [...roots[index].querySelectorAll("*")] : every("*");
      found.push(...all.filter((el) => fits(el, CONTROLS))), roots.push(...all.filter((el) => el.shadowRoot).map((el) => el.shadowRoot));
    }
    return found.map((el) => ({ el, label: labelOf2(el) })).filter(({ el, label }) => label && !P.hidden(el));
  }, consentBanner = (el, pinned = !1) => {
    let about = !1;
    for (let box = up(el), depth = 0; box && depth < 10; box = up(box), depth++)
      if (about ||= /cookie|consent|privacy|gdpr|onetrust|didomi|cmp/i.test(callsItself(box)) || /cookie|consent/i.test((box.textContent || "").slice(0, 2e3)), about && (!pinned || /fixed|sticky/.test(getComputedStyle(box).position))) return box;
    return null;
  };
  P.declineConsent = () => {
    let controls = shownControls(), press = ({ el, label }) => (el.click(), { ok: !0, done: label }), decline = controls.find(({ el, label }) => DECLINE.test(label) && consentBanner(el));
    if (decline) return press(decline);
    let close = controls.find(({ el, label }) => CLOSE.test(label) && consentBanner(el, !0));
    if (close) return press(close);
    let accept = controls.find(({ el, label }) => ACCEPT.test(label) && consentBanner(el, !0));
    return accept ? (hide(consentBanner(accept.el, !0)), hideEmptyCovers(), { ok: !0, done: "hidden" }) : { ok: !0, done: "" };
  };
  P.coveringPopup = () => {
    for (let height of [0.5, 0.3, 0.7]) {
      let box = null;
      for (let el = hitAt(document, innerWidth / 2, innerHeight * height); el && el !== document.body && el !== document.documentElement; el = up(el)) {
        if (!fits(el, "dialog[open],[role=dialog],[role=alertdialog],[aria-modal=true]") && getComputedStyle(el).position !== "fixed")
          continue;
        let size = el.getBoundingClientRect();
        size.width * size.height >= innerWidth * innerHeight * 0.25 && (box = el);
      }
      if (!box) continue;
      let [all, its] = [(document.body.innerText || "").length, (box.innerText || "").length];
      if (fits(box, "main,[role=main]") || box.querySelector("main,[role=main]") || all > 400 && its > all * 0.6)
        continue;
      if (!its && !box.querySelector(`${CONTROLS},input,select,textarea,img,video,iframe,canvas`))
        return { box, close: null, name: "", empty: !0 };
      let close = [
        ...box.querySelectorAll(`${CONTROLS},[aria-label],[class*=close i],[id*=close i]`)
      ].find((el) => {
        let label = labelOf2(el);
        return P.hidden(el) || NOT_CLOSE.test(label) ? !1 : CLOSE.test(label) || /^(close|dismiss)\b/i.test(attr(el, "aria-label") || "") || /close|dismiss/i.test(callsItself(el)) && label.length <= 3;
      }), heading = box.querySelector("h1,h2,h3,[role=heading]");
      return {
        box,
        close: close ?? null,
        name: P.clip(
          attr(box, "aria-label") || heading?.textContent || box.innerText || box.textContent,
          80
        )
      };
    }
    return null;
  };
  var pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  P.dismissPopup = async () => {
    let popup = S.acted ? null : P.coveringPopup();
    if (!popup) return { ok: !0, done: "" };
    let gone = () => !popup.box.isConnected || P.hidden(popup.box) || P.coveringPopup()?.box !== popup.box;
    if (popup.close && (popup.close.click(), await pause(400), gone()))
      return { ok: !0, done: "closed" };
    if (!popup.empty) {
      for (let type of ["keydown", "keyup"])
        (activeOf(document) ?? document.body).dispatchEvent(
          new KeyboardEvent(type, { key: "Escape", code: "Escape", keyCode: 27, bubbles: !0 })
        );
      if (await pause(300), gone()) return { ok: !0, done: "closed" };
    }
    return hide(popup.box), hideEmptyCovers(), { ok: !0, done: "hidden" };
  };

  // page-script/sign_in.ts
  var SIGN_IN_PLACES = [
    [/(^|\.)accounts\.google\.com$/],
    [/(^|\.)login\.microsoftonline\.com$/],
    [/(^|\.)login\.live\.com$/],
    [/(^|\.)(appleid|idmsa)\.apple\.com$/],
    [/(^|\.)signin\.aws\.amazon\.com$/],
    [/(^|\.)okta\.com$/],
    [/(^|\.)auth0\.com$/],
    [/(^|\.)login\.yahoo\.com$/],
    [/(^|\.)id\.atlassian\.com$/],
    [/(^|\.)amazon\.[a-z.]+$/, /^\/ap\/(signin|mfa|cvf)/],
    [/(^|\.)github\.com$/, /^\/(login|session)\b/],
    [/(^|\.)linkedin\.com$/, /^\/(login|uas\/login|checkpoint)/]
  ], SIGN_IN_PATH = /\/(sign[-_]?in|log[-_]?in|signon|sso|session\/new|users\/sign_in|oauth2?\/authorize|auth\/(login|signin))\b/i, USER_FIELD = /^(user(name)?|login|email|e-mail|identifier|account|loginfmt)$/i;
  P.signIn = () => {
    let shown = every("input").filter((el) => !el.disabled && !P.hidden(el)), users = shown.filter((el) => {
      let auto = (attr(el, "autocomplete") || "").toLowerCase().split(/\s+/).pop();
      return auto === "username" || auto === "email" || el.type === "email" || USER_FIELD.test(attr(el, "name") || attr(el, "id") || "");
    }), place = SIGN_IN_PLACES.some(
      ([host, path]) => host.test(location.hostname) && (!path || path.test(location.pathname))
    );
    return {
      ok: !0,
      signIn: shown.some((el) => ["password", "one-time code"].includes(P.secret(el))) || place || users.length === 1 && SIGN_IN_PATH.test(location.pathname)
    };
  };

  // page-script/steps.ts
  P.prepareAt = ({ x, y }) => {
    S.acted = !0;
    let hit = x >= 0 && y >= 0 && x < innerWidth && y < innerHeight ? hitAt(document, x, y) : null;
    return hit ? fits(hit, FRAME) ? fail(IN_A_FRAME) : judged(hit, { hit, x, y }) : fail("That point isn't on the page's view.");
  };
  P.point = (args) => {
    let found = target(args);
    if (!found.ok) return found;
    let at = reach(found.el);
    return at.ok ? {
      ok: !0,
      x: at.x,
      y: at.y,
      name: P.describe(found.el),
      targets: lockTargets([found.el], "click")
    } : at;
  };
  var TICKS = "input[type=checkbox],input[type=radio]", ROLES = "[role=checkbox],[role=radio],[role=switch],[role=menuitemcheckbox],[role=menuitemradio]", ticked = (el) => {
    if (fits(el, TICKS)) return el.checked;
    let said = attr(el, "aria-checked") ?? attr(el, "aria-pressed");
    return said === null ? null : said === "true";
  };
  P.tick = (args) => {
    let found = target(args);
    if (!found.ok) return found;
    let box = found.el.control ?? found.el.querySelector(`${TICKS},${ROLES}`) ?? found.el, state = ticked(box) ?? ticked(found.el);
    return state === null ? fail(`${P.describe(found.el)} isn't a box to tick.`) : {
      ok: !0,
      name: P.describe(found.el),
      ticked: state,
      stays: fits(box, "input[type=radio],[role=radio],[role=menuitemradio]")
    };
  };
  P.focus = (args) => {
    let found = target(args);
    if (!found.ok) return found;
    let stopped = usable(found.el);
    if (stopped) return stopped;
    let el = fieldIn(found.el);
    return el.focus(), contains(el, activeOf(el.ownerDocument)) ? { ok: !0, name: P.describe(el) } : fail(`${P.describe(el)} didn't take the focus.`);
  };
  P.selectAll = (args) => {
    let found = target(args);
    if (!found.ok) return found;
    let el = fieldIn(found.el), secret = P.secret(el);
    if (secret) return fail(`This is a ${secret} field. The person fills it in themselves.`);
    let stopped = usable(el);
    return stopped || (P.editable(el) ? (el.focus(), typeof el.select == "function" ? el.select() : el.ownerDocument.defaultView.getSelection().selectAllChildren(el), { ok: !0, name: P.describe(el) }) : fail(`${P.describe(el)} isn't a field to write in.`));
  };
  P.reveal = (args) => {
    let found = target(args);
    return found.ok ? (found.el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" }), { ok: !0, name: P.describe(found.el), box: boxOf(found.el) }) : found;
  };
  P.highlight = (args) => {
    let found = target(args);
    if (!found.ok) return found;
    found.el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    let doc = found.el.ownerDocument;
    doc.getElementById("misty-agent-highlight")?.remove();
    let at = found.el.getBoundingClientRect(), frame = doc.createElement("div");
    return frame.id = "misty-agent-highlight", frame.setAttribute("aria-hidden", "true"), frame.setAttribute("data-misty-agent-cursor", ""), frame.style.cssText = `position:fixed;left:${at.left - 4}px;top:${at.top - 4}px;width:${at.width + 8}px;height:${at.height + 8}px;box-sizing:border-box;border:2px solid #3b82f6;border-radius:6px;box-shadow:0 0 0 4px rgb(59 130 246 / 25%);pointer-events:none;z-index:2147483646`, doc.documentElement.append(frame), setTimeout(() => frame.remove(), 5e3), { ok: !0, name: P.describe(found.el) };
  };
  P.labels = ({ shown }) => {
    if (document.getElementById("misty-agent-labels")?.remove(), !shown) return { ok: !0 };
    let sheet = document.createElement("div");
    sheet.id = "misty-agent-labels", sheet.setAttribute("aria-hidden", "true"), sheet.setAttribute("data-misty-agent-cursor", ""), sheet.style.cssText = "position:fixed;inset:0;pointer-events:none;z-index:2147483646";
    for (let { ref } of P.build(document, { maxRefs: 300 }).interactive) {
      let el = S.refs.get(ref)?.el;
      if (!el || el.ownerDocument !== document || !visible(el)) continue;
      let at = el.getBoundingClientRect();
      if (at.bottom < 0 || at.right < 0 || at.top > innerHeight || at.left > innerWidth) continue;
      let frame = document.createElement("div");
      frame.style.cssText = `position:absolute;left:${at.left}px;top:${at.top}px;width:${at.width}px;height:${at.height}px;box-sizing:border-box;outline:1px solid #e11d48`;
      let name = document.createElement("span");
      name.textContent = ref, name.style.cssText = `position:absolute;left:0;top:${at.top < 14 ? 0 : -13}px;font:600 11px/13px ui-monospace,monospace;color:#fff;background:#e11d48;padding:0 3px;border-radius:2px;white-space:nowrap`, frame.append(name), sheet.append(frame);
    }
    return document.documentElement.append(sheet), { ok: !0 };
  };
  var boxOf = (el) => {
    let box = el.getBoundingClientRect(), [x, y, width, height] = [box.left, box.top, box.width, box.height].map(Math.round);
    return { x, y, width, height };
  }, MOST = 2e4, cut = (text) => ({ value: text.slice(0, MOST), truncated: text.length > MOST }), STYLES = [
    "display",
    "position",
    "color",
    "background-color",
    "font-family",
    "font-size",
    "font-weight",
    "line-height",
    "margin",
    "padding",
    "border",
    "border-radius",
    "width",
    "height",
    "gap",
    "opacity",
    "z-index",
    "overflow",
    "visibility"
  ], htmlOf = (el) => {
    let copy = el.cloneNode(!0), fieldsOf2 = (root) => [root, ...root.querySelectorAll("input,textarea")], copies = fieldsOf2(copy);
    fieldsOf2(el).forEach((real, at) => {
      !fits(real, "input[type=hidden]") && !P.secret(real) || (copies[at].removeAttribute("value"), copies[at].tagName === "TEXTAREA" && (copies[at].textContent = ""));
    });
    for (let script of copy.querySelectorAll(
      "script:not([src]),meta[name*=csrf i],meta[name*=token i]"
    ))
      script.remove();
    return copy.outerHTML;
  };
  P.get = (args) => {
    let { what, name } = args;
    if (what === "count")
      try {
        return { ok: !0, value: every(String(args.selector ?? "")).length };
      } catch {
        return fail("Counting takes a CSS selector.");
      }
    let found = args.selector ? P.pick(args) : { ok: !0, el: document.documentElement };
    if (!found.ok) return found;
    let el = found.el;
    if (what === "text") return { ok: !0, ...cut(el.innerText ?? el.textContent ?? "") };
    if (what === "html") return { ok: !0, ...cut(htmlOf(el)) };
    if (what === "box") return { ok: !0, value: boxOf(el) };
    if (what === "styles") {
      let style = el.ownerDocument.defaultView.getComputedStyle(el), wanted = name ? [String(name)] : STYLES;
      return {
        ok: !0,
        value: Object.fromEntries(wanted.map((one2) => [one2, style.getPropertyValue(one2)]))
      };
    }
    let secret = P.secret(el) || fits(el, "input[type=hidden]") && "hidden";
    if (what === "value") {
      let field = fieldIn(el), kept = P.secret(field) || fits(field, "input[type=hidden]") && "hidden";
      return kept ? fail(`This is a ${kept} field, so its value stays on the page.`) : "value" in field ? { ok: !0, ...cut(String(field.value ?? "")) } : fail(`${P.describe(el) || "That"} holds no value.`);
    }
    if (what === "attribute") {
      if (!name) return fail("Say which attribute with name.");
      if (secret && String(name).toLowerCase() === "value")
        return fail(`This is a ${secret} field, so its value stays on the page.`);
      let value = attr(el, String(name));
      return value === null ? { ok: !0, value: null } : { ok: !0, ...cut(value) };
    }
    return fail("Say what to get: text, html, value, attribute, count, box or styles.");
  };
  var visible = (el) => {
    let box = el.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && !P.hidden(el);
  };
  P.is = (args) => {
    let found = target(args);
    if (!found.ok) return found;
    let el = found.el, answer = {
      visible: () => visible(el),
      enabled: () => {
        for (let node = el; node; node = up(node))
          if (fits(node, ":disabled,[aria-disabled=true]")) return !1;
        return !0;
      },
      checked: () => ticked(el.control ?? el) === !0,
      focused: () => contains(el, activeOf(el.ownerDocument))
    }[args.state];
    return answer ? { ok: !0, name: P.describe(el), value: answer() } : fail("Say which state: visible, enabled, checked or focused.");
  };
  P.waitFor = ({ selector, documentId, text, gone }) => {
    let met = [];
    if (selector) {
      let found = P.pick({ selector, documentId });
      if (found.notASelector) return found;
      met.push((found.ok && visible(found.el)) !== !!gone);
    }
    if (text) {
      let words2 = (document.body?.innerText ?? "").replace(/\s+/g, " ").toLowerCase();
      met.push(words2.includes(String(text).replace(/\s+/g, " ").trim().toLowerCase()) !== !!gone);
    }
    return { ok: !0, met: met.every(Boolean) };
  };
  P.prepareInsert = () => {
    let found = P.prepareType({});
    return found.ok ? P.editable(activeOf(document)) || activeOf(document)?.shadowRoot ? found : fail("The cursor isn't in a field. Click the field or use browser_focus first.") : found;
  };
  P.prepareUpload = (args) => {
    let found = args.selector || args.label ? target(args) : { ok: !0, el: document.body };
    if (!found.ok) return found;
    let FILES = "input[type=file]", near = (el2) => {
      for (let node = el2, depth = 0; node && depth < 5; node = up(node), depth++) {
        let fields = node.querySelectorAll(FILES);
        if (fields.length === 1) return fields[0];
        if (fields.length) return null;
      }
      return null;
    }, el = fits(found.el, FILES) ? found.el : fits(found.el.control ?? found.el, FILES) ? found.el.control : near(found.el);
    return el ? el.disabled ? fail("This file field is turned off on the page.") : (S.chosen = el, {
      ok: !0,
      name: P.describe(el) || P.describe(found.el) || "a file field",
      multiple: el.multiple,
      accept: attr(el, "accept") ?? ""
    }) : fail("No single file field is there. Name it with its ref or a CSS selector.");
  };
  P.storage = ({ op, area, name, text, values }) => {
    let store = area === "session" ? sessionStorage : localStorage, size = (key) => (store.getItem(key) ?? "").length;
    if (op === "list")
      return {
        ok: !0,
        entries: Object.keys(store).slice(0, 200).map((key) => ({
          name: key,
          size: size(key),
          ...values ? { value: (store.getItem(key) ?? "").slice(0, 2e3) } : {}
        }))
      };
    if (op === "clear")
      return store.clear(), { ok: !0 };
    if (!name) return fail("Say which entry with name.");
    if (op === "get") {
      let held = store.getItem(name);
      return held === null ? fail("Nothing is stored under that name.") : values ? { ok: !0, ...cut(held) } : { ok: !0, size: held.length };
    }
    return op === "set" ? typeof text != "string" ? fail("Say what to store with text.") : (store.setItem(name, text), { ok: !0 }) : op === "delete" ? (store.removeItem(name), { ok: !0 }) : fail("Say what to do with op: list, get, set, delete or clear.");
  };

  // page-script/index.ts
  var OPERATIONS = [
    "snapshot",
    "find",
    "markdown",
    "part",
    "waitCheck",
    "settle",
    "scroll",
    "mark",
    "signIn",
    "declineConsent",
    "dismissPopup",
    "prepareClick",
    "prepareType",
    "write",
    "prepareAt",
    "point",
    "tick",
    "focus",
    "selectAll",
    "reveal",
    "highlight",
    "labels",
    "get",
    "is",
    "waitFor",
    "prepareInsert",
    "prepareUpload",
    "storage"
  ];
  P.call = async (operation, args = {}) => {
    try {
      return OPERATIONS.includes(operation) ? await P[operation](args) : { ok: !1, error: "Unknown page operation." };
    } catch (error) {
      return {
        ok: !1,
        error: `The page couldn't be read: ${String(error?.message ?? error).slice(0, 300)}`
      };
    }
  };
})();
