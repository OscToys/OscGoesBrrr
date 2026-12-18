import * as ReactDOM from 'react-dom/client';
import 'bootstrap/dist/css/bootstrap.css';
import './styles.scss';
import Main from "./components/Main";
import React from "react";
import createCache from "@emotion/cache";
import {CacheProvider} from "@emotion/react";
import {createTheme, CssBaseline, ThemeProvider} from "@mui/material";
import {Provider as JotaiProvider} from "jotai";
import onDocumentReady from './utils/onDocumentReady';
import {i18n, LanguageContext} from './language';
import {jaJP} from '@mui/material/locale';

onDocumentReady(() => {
  const div = document.querySelector<HTMLDivElement>('#maindiv');
  if (!div) throw new Error('Missing renderer mount point');
  const cache = createCache({
    key: 'mui',
    container: document.head ?? document.body,
  });
  const root = ReactDOM.createRoot(div);
  function render(language: string) {
    document.documentElement.lang = language;
    const theme = createTheme(
      {
        palette: {
          mode: 'dark',
          primary: {main: '#5fa3ff'},
          success: {main: '#2e7d32'},
        },
      },
      language === 'ja' ? jaJP : {},
    );
    root.render(React.createElement(
      CacheProvider,
      {value: cache},
      React.createElement(
        JotaiProvider,
        null,
        React.createElement(
          ThemeProvider,
          {theme},
          React.createElement(CssBaseline),
          React.createElement(
            LanguageContext.Provider,
            {value: language},
            React.createElement(Main),
          ),
        ),
      ),
    ));
  }
  i18n.on('languageChanged', render);
  render(i18n.language);
});
