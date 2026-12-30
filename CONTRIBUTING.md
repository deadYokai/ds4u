# Contributing

- All changes must go through a Merge Request/Pull request.
- Direct pushes to `main` are disabled.
- The maintainer reserves the right to reject any contribution.
- By submitting code, you agree it is your own work.

## Localization

The application uses TOML files for localization. Each locale is stored in its own file under the `locales/` directory.

### Locale format

Each locale file must identify its language using the `[meta]` section and the `language_name` field.

For example, `locales/en.toml`:

```toml
[meta]
language_name = "English"

[settings]
language = "Language"
language_auto = "Auto (system)"
```

And `locales/uk.toml`:

```toml
[meta]
language_name = "Українська"

[settings]
language = "Мова"
language_auto = "Автоматично (системна)"
```

### Adding a new language

To add a new language, create a new TOML file in the `locales/` directory using the appropriate language code as its filename.

For example, to add German, create `locales/de.toml`:

```toml
[meta]
language_name = "Deutsch"
```

That's all that is required for the language to appear in the language selection list.

You can then add the translated strings under the appropriate sections, following the structure and keys used by the existing locale files.

### Translation guidelines

- Keep all TOML keys unchanged. Only translate their values.
- Preserve format placeholders such as `%{name}`, `%{e}`, and `%{amount}` exactly.
- Preserve section names and the overall file structure.
- Use natural, consistent terminology throughout the interface.
- Do not translate technical identifiers, button labels, protocol names, or other values that must remain compatible with the application.
- Use the existing English locale as the reference for missing or untranslated strings.
