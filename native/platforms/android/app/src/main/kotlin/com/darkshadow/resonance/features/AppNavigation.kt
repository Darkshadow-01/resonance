package com.darkshadow.resonance.features

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import com.darkshadow.resonance.ui.icons.ResonanceIcons

enum class MainDestination(
    val label: String,
    val icon: ImageVector,
    val tourKey: String?,
) {
    LIBRARY("Library", Icons.AutoMirrored.Filled.List, "nav-library"),
    PLAYER("Player", Icons.Filled.PlayArrow, "nav-player"),
    EQ("EQ", ResonanceIcons.Equalizer, null),
    SETTINGS("Settings", Icons.Filled.Settings, "nav-settings"),
}

val MAIN_DESTINATIONS: List<MainDestination> = MainDestination.entries

@Composable
fun MainNavigationBar(
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    onTourAction: (String) -> Unit = {},
    modifier: Modifier = Modifier,
) {
    NavigationBar(modifier = modifier) {
        MAIN_DESTINATIONS.forEachIndexed { index, destination ->
            NavigationBarItem(
                selected = selectedIndex == index,
                onClick = {
                    onSelect(index)
                    destination.tourKey?.let(onTourAction)
                },
                icon = { Icon(destination.icon, contentDescription = null) },
                label = { Text(destination.label) },
                modifier = if (destination.tourKey != null) {
                    Modifier.tourTarget(destination.tourKey)
                } else {
                    Modifier
                },
            )
        }
    }
}

@Composable
fun MainNavigationRail(
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    onTourAction: (String) -> Unit = {},
    modifier: Modifier = Modifier,
) {
    NavigationRail(modifier = modifier) {
        MAIN_DESTINATIONS.forEachIndexed { index, destination ->
            NavigationRailItem(
                selected = selectedIndex == index,
                onClick = {
                    onSelect(index)
                    destination.tourKey?.let(onTourAction)
                },
                icon = { Icon(destination.icon, contentDescription = null) },
                label = { Text(destination.label) },
                modifier = if (destination.tourKey != null) {
                    Modifier.tourTarget(destination.tourKey)
                } else {
                    Modifier
                },
            )
        }
    }
}
