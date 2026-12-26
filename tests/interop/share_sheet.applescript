-- Opens the share sheet of the running app with the button in its window, like a person who uses a
-- screen reader.
on run
  tell application "System Events" to set frontmost of process "ferrydrop-app" to true
  repeat 10 times
    tell application "System Events" to set theWindow to window 1 of process "ferrydrop-app"
    set theButton to my findButton(theWindow)
    if theButton is not missing value then
      tell application "System Events" to click theButton
      delay 2
      return "OK: opened the share sheet"
    end if
    -- The first question makes the web view prepare its content for screen readers.
    delay 1
  end repeat
  tell application "System Events" to set found to entire contents of window 1 of process "ferrydrop-app"
  error "The window has no button for AirDrop. It has " & (count of found) & " elements"
end run

on findButton(theParent)
  tell application "System Events"
    repeat with theElement in UI elements of theParent
      if role of theElement is "AXButton" then
        if my describeElement(theElement) contains "AirDrop" then return contents of theElement
      else
        set theButton to my findButton(theElement)
        if theButton is not missing value then return theButton
      end if
    end repeat
  end tell
  return missing value
end findButton

on describeElement(theElement)
  tell application "System Events"
    set texts to ""
    repeat with theKey in {"AXTitle", "AXDescription", "AXValue"}
      try
        set texts to texts & " " & (value of attribute theKey of theElement)
      end try
    end repeat
  end tell
  return texts
end describeElement
