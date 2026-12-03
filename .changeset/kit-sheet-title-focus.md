---
openbudget_app: fix
---

# Sheet titles take focus once and let it go

Sheets now title themselves with `calm::sheet_title`, which takes focus once when the sheet opens and stays out of `calm::on_arrival`. Before this, a sheet over a page built two arrivals in every build. Each one took focus back from the other and rebuilt the screen, so Tab could never leave the sheet's title. The keypad's Done is back in the Tab order, so the web dialog's Tab wrap has a last control it can reach. Closing the phone tab bar's add sheet now returns focus to the tab bar's Add.
